use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::{CONFIG, PLUGIN_LABEL, Tes3mpPlugin, opcodes::Opcode, system, transport::Link};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::client::transport::TransportRead;

pub(super) struct Live {
    pub link: Link,
    pub guid: u64,
    pub name: String,
    pub accepted: bool,
    pub joined: bool,
    pub ready: bool,
    sender: Sender<Vec<Packet>>,
    next_tick: Instant,
}

struct Reader;

impl BytesRead for Reader {
    fn read(&mut self, buffer: &mut [u8], _: &CtxMap) -> Result<Packet> {
        // CrabNet delivers complete game messages. The first byte is the
        // opcode, followed by the subject GUID and the bit-packed payload.
        let (&id, body) = buffer.split_first().context("Empty TES3MP message")?;
        let mut packet = Packet::default();
        packet.set_opcode(id.into());
        packet.set_packet_name(
            Opcode::get_opcode_name(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("TES3MP_{id:02X}")),
        );
        packet.set_packet_size(buffer.len());
        packet.set_body(body.to_vec());
        Ok(packet)
    }
}

struct Datagram;

impl Serializer for Datagram {
    fn serialize(&mut self, packet: &Packet, _: &CtxMap) -> Result<Vec<u8>> {
        // Only the link's private UDP frames go on the wire. In particular
        // an inspected or replayed game packet cannot be sent back.
        ensure!(
            matches!(packet.metadata.opcode, PacketOpcode::None)
                && packet.metadata.packet_type == PacketType::Outgoing
                && packet.content.body.is_empty()
                && packet.content.encoded_body.is_some(),
            "TES3MP is an observer"
        );
        Ok(packet.outgoing_body()?.to_vec())
    }

    fn disconnect_datagram(&self, ctx: &CtxMap) -> Option<Vec<u8>> {
        ctx.get::<Live>()?.link.disconnect()
    }
}

#[async_trait]
impl NetworkPlugin for Tes3mpPlugin {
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
            // Control datagrams include the server password and transport
            // ACKs. Only received TES3MP messages are needed for replay.
            allowed: |p| p.metadata.packet_type == PacketType::Incoming,
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(20)),
            read_timeout: Some(Duration::from_secs(20)),
            ..Default::default()
        }
    }

    async fn on_connect(
        &self,
        sender: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: SharedContext,
    ) -> Result<()> {
        let conn = self.connection()?.clone();
        let addr = conn.address()?;
        let (name, manifest) = tokio::task::spawn_blocking(move || {
            let manifest = system::manifest(&conn.checksums()?)?;
            anyhow::Ok((conn.name, manifest))
        })
        .await??;
        let guid = rand::random_range(1..=0x001f_ffff_ffff_ffffu64);
        context.write().await.insert(Live {
            guid,
            name,
            link: Link::new(addr, guid, manifest),
            accepted: false,
            joined: false,
            ready: false,
            sender,
            next_tick: Instant::now(),
        });
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<Live>();
        ctx.remove::<super::events::Tracker>();
    }

    async fn read_next_packet(
        &self,
        rx: &mut dyn TransportRead,
        reader: &mut dyn BytesRead,
        buffer: &mut Vec<u8>,
        ctx: &SharedContext,
    ) -> Result<Packet, AttemptError> {
        buffer.resize(65536, 0);
        loop {
            let (sender, output, packet, deadline) = {
                let mut guard = ctx.write().await;
                let live = guard.get_mut::<Live>().context("Missing TES3MP link")?;
                if Instant::now() >= live.next_tick {
                    live.link.tick()?;
                    live.next_tick = Instant::now() + Duration::from_millis(100);
                }
                (
                    live.sender.clone(),
                    live.link.take_output(),
                    live.link.inbox.pop_front(),
                    live.next_tick,
                )
            };
            if !output.is_empty() {
                let queue = output
                    .into_iter()
                    .map(|bytes| {
                        let mut packet = Packet::default();
                        packet.set_type(PacketType::Outgoing);
                        packet.set_encoded_body(bytes);
                        packet
                    })
                    .collect();
                sender
                    .send(queue)
                    .await
                    .map_err(|_| AttemptError::Command(Echo::Drop))?;
            }
            if let Some(mut payload) = packet {
                return Ok(reader.read(&mut payload, &*ctx.read().await)?);
            }
            tokio::select! {
                _ = tokio::time::sleep_until(deadline.into()) => {}
                result = rx.read(buffer) => {
                    let n = result.map_err(|e| match e.downcast_ref::<std::io::Error>() {
                        Some(err) => AttemptError::Disconnected(DisconnectReason::Transport(err.kind())),
                        None => AttemptError::Local(e),
                    })?;
                    let mut guard = ctx.write().await;
                    let live = guard.get_mut::<Live>().context("Missing TES3MP link")?;
                    live.link.receive(&buffer[..n])?;
                }
            }
        }
    }
}
