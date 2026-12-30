mod datagram;
mod join;
mod requests;

use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::{CONFIG, NecessePlugin, PLUGIN_LABEL, events::Tracker, opcodes::Opcode};
use crate::client::{SharedContext, prelude::*, transport::TransportRead};

struct Live {
    frames: datagram::Frames,
    join: join::Join,
    outgoing: Sender<Vec<Packet>>,
    tick: Instant,
}

struct Reader;

impl BytesRead for Reader {
    fn read(&mut self, data: &mut [u8], _: &CtxMap) -> Result<Packet> {
        // The reassembler retains just the type and the contiguous game body.
        let (kind, body) = data.split_first_chunk().context("Missing Necesse opcode")?;
        let op = u16::from_be_bytes(*kind);
        let mut packet = Packet::default();
        packet.set_opcode(op.into());
        packet.set_packet_name(
            Opcode::get_opcode_name(op)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("NECESSE_{op}")),
        );
        packet.set_packet_size(data.len());
        packet.set_body(body.to_vec());
        Ok(packet)
    }
}

struct Datagram;

impl Serializer for Datagram {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        ensure!(
            matches!(packet.metadata.opcode, PacketOpcode::None)
                && packet.metadata.packet_type == PacketType::Outgoing
                && packet.content.body.is_empty()
                && packet.content.encoded_body.is_some(),
            "Necesse accepts only private observer requests"
        );
        Ok(packet.outgoing_body()?.to_vec())
    }

    fn disconnect_datagram(&self, ctx: &CtxMap) -> Option<Vec<u8>> {
        Some(datagram::disconnect(ctx.get::<Live>()?.join.slot()?))
    }
}

pub(super) fn observe(
    ctx: &mut CtxMap,
    op: u16,
    data: &serde_json::Value,
) -> Result<Vec<HandlerOutput>> {
    match ctx.get_mut::<Live>() {
        Some(live) => live.join.receive(op, data),
        None => Ok(Vec::new()), // TEN playback never drives a connection.
    }
}

#[async_trait]
impl NetworkPlugin for NecessePlugin {
    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn protocol(&self) -> Protocol {
        Protocol::UDP
    }

    fn remote_addr(&self) -> Result<Option<String>> {
        Ok(Some(self.connection()?.address()?.to_string()))
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(Reader)
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(Datagram)
    }

    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: CONFIG,
            // Exclude the observer identity, password field and session echo.
            allowed: |p| p.metadata.packet_type == PacketType::Incoming,
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(30)),
            read_timeout: Some(Duration::from_secs(20)),
            ..Default::default()
        }
    }

    fn recovery_action(&self, reason: &DisconnectReason, _: u32) -> RecoveryAction {
        if matches!(reason, DisconnectReason::Protocol(join::SERVER_STOPPED))
            || reason.is_transient()
        {
            RecoveryAction::Retry
        } else {
            RecoveryAction::Stop
        }
    }

    async fn on_connect(
        &self,
        outgoing: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: SharedContext,
    ) -> Result<()> {
        let config = self.connection()?.clone();
        let join = tokio::task::spawn_blocking(move || join::Join::new(&config)).await??;
        context.write().await.insert(Live {
            join,
            outgoing,
            frames: datagram::Frames::default(),
            tick: Instant::now(),
        });
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        // Leave the final replay frame available for inspection. Processor
        // initialization replaces it before a new stream can publish anything.
        if ctx.remove::<Live>().is_some() {
            Tracker::restart(ctx);
        }
    }

    async fn read_next_packet(
        &self,
        rx: &mut dyn TransportRead,
        reader: &mut dyn BytesRead,
        buffer: &mut Vec<u8>,
        ctx: &SharedContext,
    ) -> Result<Packet, AttemptError> {
        // One extra byte detects a datagram larger than NetworkPacket.MAX_PACKET_SIZE.
        buffer.resize(1025, 0);
        loop {
            let (sender, queue, deadline) = {
                let mut guard = ctx.write().await;
                let live = guard.get_mut::<Live>().context("No Necesse connection")?;
                let now = Instant::now();
                if now >= live.tick {
                    live.frames.expire(now);
                    live.join.retry(now);
                    live.tick = now + Duration::from_secs(1);
                }
                (live.outgoing.clone(), live.join.drain(), live.tick)
            };
            if !queue.is_empty() {
                let batch = queue
                    .into_iter()
                    .map(|bytes| {
                        let mut p = Packet::default();
                        p.set_type(PacketType::Outgoing);
                        p.set_encoded_body(bytes);
                        p
                    })
                    .collect();
                sender
                    .send(batch)
                    .await
                    .map_err(|_| AttemptError::Command(Echo::Drop))?;
            }
            tokio::select! {
                _=tokio::time::sleep_until(deadline.into())=>{}
                result=rx.read(buffer)=>{
                    let n=result.map_err(|e|match e.downcast_ref::<std::io::Error>(){
                        Some(err)=>AttemptError::Disconnected(DisconnectReason::Transport(err.kind())),
                        None=>AttemptError::Local(e),
                    })?;
                    let mut guard=ctx.write().await;
                    let live=guard.get_mut::<Live>().context("No Necesse connection")?;
                    let Some(mut message)=live.frames.receive(&buffer[..n])? else { continue; };
                    live.join.redact(&mut message);
                    if let Some((id,body))=message.split_first_chunk_mut::<2>()
                        && u16::from_be_bytes(*id)==Opcode::MOB_NETWORK_FIELDS {
                        super::decode::redact(body,|d|super::mob::network_fields::read(d,&guard));
                    }
                    return Ok(reader.read(&mut message,&guard)?);
                }
            }
        }
    }
}
