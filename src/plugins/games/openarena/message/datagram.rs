use anyhow::{Result, ensure};
use async_trait::async_trait;
use serde_json::{Value, json};

use super::service_handler;
use super::types::{MessageState, Service};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::openarena::decode::{Decoder, message_end};
use crate::plugins::games::openarena::huffman::Reader;
use crate::plugins::games::openarena::network::apply_mask;
use crate::plugins::games::openarena::opcodes::ServerOpcode as Opcode;
use crate::plugins::games::openarena::{Phase, Session};

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        // Commit a complete datagram atomically. A truncated update cannot alter
        // the delta base or advance the reliable command acknowledgements.
        let mut session = Session::get(&*context.read().await)?.clone();
        let was_ready = !session.snapshots.is_empty();
        let (message, mut data) = parse(packet, &mut session)?;
        let rejection = message.prepare(&mut session, &mut data).await;
        packet.set_json(data.to_string());
        if session.phase == Phase::Replay {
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

// Store a channel-independent message. Legacy datagrams refer to a command
// acknowledged on this connection, which won't be in the offline session.
pub(in crate::plugins::games::openarena) fn normalize(
    body: &mut [u8],
    session: &Session,
) -> Result<()> {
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
    // Server netchan sequence in little endian. Snapshots refer back to this number even when
    // the intervening datagrams contain only commands.
    let seq = u32::from_le_bytes(header.try_into()?);
    let mut d = Decoder::new(payload);
    d.offsets
        .bytes
        .insert("sequence".into(), MetadataValue { offset: 0, size: 4 });
    // Last reliable client command accepted by the server (CL_ParseServerMessage). The
    // channel sequence and this command counter advance independently.
    let ack = d.number("reliable_ack", 32)?;
    if session.phase != Phase::Replay {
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
        // Eight decoded bits select a service. Huffman coding makes the number of wire bits
        // variable, so continue at the shared cursor.
        let opcode = d.input.byte()?;
        if opcode == Opcode::SVC_EOF {
            break start..d.input.decoded.bit;
        }
        let handler = service_handler(opcode).ok_or_else(|| {
            anyhow::anyhow!("Unknown server opcode {opcode} at bit {}", d.input.bit)
        })?;
        handler.handle(Service {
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
