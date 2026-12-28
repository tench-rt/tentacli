use anyhow::{Result, ensure};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;

use super::command::CommandProcessor;
use super::decode::{Decoder, message_end};
use super::download::DownloadProcessor;
use super::gamestate::GameStateProcessor;
use super::huffman::Reader;
use super::network::apply_mask;
use super::opcodes::ServerOpcode as Opcode;
use super::snapshot::SnapshotProcessor;
use super::voice::VoiceProcessor;
use super::world::info;
use super::{Session, pure};

pub(super) struct ChannelProcessor;

impl Processor for ChannelProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> Result<Vec<Box<dyn PacketHandler>>> {
        // There is no single opcode on a netchan header. The first service
        // follows the Huffman-coded acknowledgement inside the payload.
        Ok(match opcode {
            PacketOpcode::None => vec![Box::new(Datagram)],
            _ => vec![],
        })
    }
}

struct Datagram;

#[async_trait]
impl PacketHandler for Datagram {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> Result<Vec<HandlerOutput>> {
        // Commit a complete datagram atomically. A truncated update cannot alter
        // the delta base or advance the reliable command acknowledgements.
        let mut session = Session::get(&*context.read().await)?.clone();
        let was_ready = !session.snapshots.is_empty();
        let (message, mut data) = parse(packet, &mut session)?;
        let rejection = message.prepare(&mut session, &mut data).await;
        packet.set_json(data.to_string());
        if session.phase == super::Phase::Replay {
            return Ok(vec![HandlerOutput::Requests(vec![session.update()])]);
        }
        if let Some(reason) = rejection? {
            return Ok(session.reject(reason));
        }
        let ready = !was_ready && !session.snapshots.is_empty();
        session.update_camera()?;
        let reply = session.reply(false)?;
        Ok(session.outputs(reply, ready))
    }
}

#[derive(Default)]
pub(super) struct MessageState {
    pub(super) feed: Option<u32>,
    pub(super) disconnect: Option<String>,
}

impl MessageState {
    async fn prepare(self, session: &mut Session, data: &mut Value) -> Result<Option<String>> {
        if let Some(reason) = self.disconnect {
            return Ok(Some(format!("OpenArena disconnected: {reason}")));
        }
        let Some(game) = &mut session.game else {
            return Ok(None);
        };
        if info(game.player(game.client_id), "t").is_some_and(|team| team != "3") {
            return Ok(Some(
                "OpenArena server assigned a playing team instead of spectator".into(),
            ));
        }
        let Some(feed) = self.feed else {
            return Ok(None);
        };
        let state = game.clone();
        let config = session.config.clone();
        let assets =
            tokio::task::spawn_blocking(move || pure::load(&config.game, &state, feed)).await?;
        let (command, map_data) = match assets {
            Ok(assets) => assets,
            Err(error) => return Ok(Some(format!("OpenArena PK3: {error}"))),
        };
        Arc::make_mut(game).map_data = Arc::new(map_data);
        // The checksum feed follows the baselines. Only now can the first
        // packet use the same local map details as subsequent snapshots.
        game.annotate_map(data, session.snapshots.back().map(Arc::as_ref));
        if let Some(command) = command
            && session.phase != super::Phase::Replay
        {
            session.queue(command)?;
        }
        Ok(None)
    }
}

// Store a channel-independent message. Legacy datagrams refer to a command
// acknowledged on this connection, which won't be in the offline session.
pub fn normalize(body: &mut [u8], session: &Session) -> Result<()> {
    ensure!(body.len() > 4, "Missing OpenArena payload");
    if session.config.game.legacy {
        let (header, payload) = body.split_at_mut(4);
        let seq = u32::from_le_bytes(header.try_into()?);
        let ack = Reader::new(payload).peek_bits(32)?;
        let command = session.acknowledged(ack)?;
        apply_mask(payload, 4, session.challenge ^ seq, command);
    }
    Ok(())
}

// A service has no independent length or byte alignment. Its processor
// consumes exactly one record and leaves the cursor on the next service.
// Session changes remain local until the whole datagram reaches SVC_EOF.
pub(super) struct Service<'a, 'wire> {
    pub(super) opcode: u8,
    pub(super) start: usize,
    pub(super) decoder: &'a mut Decoder<'wire>,
    pub(super) session: &'a mut Session,
    pub(super) state: &'a mut MessageState,
    pub(super) data: &'a mut Value,
}

impl Service<'_, '_> {
    // Repeated commands have independent paths even when separated by other
    // service types. Each enclosing range begins at its own opcode bit.
    pub(super) fn append(
        self,
        field: &str,
        read: impl FnOnce(&mut Decoder, &mut Session, &mut MessageState) -> Result<Value>,
    ) -> Result<()> {
        let index = self.data[field].as_array().map_or(0, Vec::len);
        let key = format!("{field}/{index}");
        let record = self
            .decoder
            .field_from(&key, self.start, |d| read(d, self.session, self.state))?;
        match &mut self.data[field] {
            Value::Null => self.data[field] = Value::Array(vec![record]),
            Value::Array(records) => records.push(record),
            _ => anyhow::bail!("Invalid OpenArena record list {field}"),
        }
        Ok(())
    }
}

pub(super) trait ServiceProcessor {
    fn process(&self, service: Service<'_, '_>) -> Result<()>;
}

struct NoOpProcessor;

impl ServiceProcessor for NoOpProcessor {
    fn process(&self, service: Service<'_, '_>) -> Result<()> {
        service.append("no_ops", |_, _, _| Ok("SVC_NOP".into()))
    }
}

fn processor(opcode: u8) -> Option<&'static dyn ServiceProcessor> {
    Some(match opcode {
        Opcode::SVC_NOP => &NoOpProcessor,
        Opcode::SVC_GAMESTATE => &GameStateProcessor,
        Opcode::SVC_SERVER_COMMAND => &CommandProcessor,
        Opcode::SVC_DOWNLOAD => &DownloadProcessor,
        Opcode::SVC_SNAPSHOT => &SnapshotProcessor,
        Opcode::SVC_VOIP_SPEEX | Opcode::SVC_VOIP_OPUS => &VoiceProcessor,
        // CONFIGSTRING and BASELINE are nested inside GAMESTATE. EOF belongs
        // to the current stream and must be consumed by its caller.
        _ => return None,
    })
}

// Choose the displayed header independently of dispatch. A trailing command
// must not hide a snapshot or the gamestate that started a recording.
fn display_opcode(previous: u8, current: u8) -> u8 {
    match current {
        Opcode::SVC_NOP if previous != Opcode::SVC_EOF => previous,
        Opcode::SVC_SERVER_COMMAND | Opcode::SVC_VOIP_SPEEX | Opcode::SVC_VOIP_OPUS
            if !matches!(previous, Opcode::SVC_EOF | Opcode::SVC_NOP) =>
        {
            previous
        }
        _ => current,
    }
}

fn parse(packet: &mut Packet, session: &mut Session) -> Result<(MessageState, Value)> {
    normalize(&mut packet.content.body, session)?;
    let (header, payload) = packet.content.body.split_at_mut(4);
    let seq = u32::from_le_bytes(header.try_into()?);
    let mut d = Decoder::new(payload);
    d.offsets
        .bytes
        .insert("sequence".into(), MetadataValue { offset: 0, size: 4 });
    let ack = d.number("reliable_ack", 32)?;
    if session.phase != super::Phase::Replay {
        session.acknowledged(ack)?;
    }
    ensure!(ack >= session.client_ack, "Stale reliable acknowledgement");
    session.client_ack = ack;
    session.incoming = seq;
    let mut result = MessageState::default();
    let mut data = json!({"sequence": seq, "reliable_ack": ack});
    let mut main = Opcode::SVC_EOF;
    let eof = loop {
        let start = d.input.decoded.bit;
        let opcode = d.input.byte()?;
        if opcode == Opcode::SVC_EOF {
            break start..d.input.decoded.bit;
        }
        let handler = processor(opcode).ok_or_else(|| {
            anyhow::anyhow!("Unknown server opcode {opcode} at bit {}", d.input.bit)
        })?;
        handler.process(Service {
            opcode,
            start,
            decoder: &mut d,
            session,
            state: &mut result,
            data: &mut data,
        })?;
        main = display_opcode(main, opcode);
    };
    let remaining = payload.len() * 8 - d.input.bit;
    message_end(&mut data, &mut d.offsets, "SVC_EOF", 4, eof, remaining);
    let decoded = d.input.decoded.data;
    d.offsets.apply(packet);
    packet.content.body.truncate(4);
    packet.content.body.extend(decoded);
    packet.metadata.decompressed = true;
    let name = Opcode::get_opcode_name(main).unwrap_or("SERVER_MESSAGE");
    packet.set_opcode(main.into());
    packet.set_packet_name(name.into());
    Ok((result, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_top_level_service_records_start_a_processor() {
        for &opcode in Opcode::ALL {
            let nested_or_end = matches!(
                opcode,
                Opcode::SVC_CONFIGSTRING | Opcode::SVC_BASELINE | Opcode::SVC_EOF
            );
            assert_eq!(
                processor(opcode).is_some(),
                !nested_or_end,
                "{:?}",
                Opcode::get_opcode_name(opcode)
            );
        }
    }
}
