use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

use super::decode::Decode;
use super::frame;
use super::lobby::{Session, Slot};
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct HeartbeatProcessor;

impl Processor for HeartbeatProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match frame::tag(opcode) {
            Some(Opcode::KPAL) => vec![Box::new(Decode(|p| Slot::unpack(p).map(drop)))],
            Some(Opcode::PNGU) => vec![Box::new(Probe)],
            Some(Opcode::PNGR) => vec![Box::new(Decode(|p| Incoming::unpack(p).map(drop)))],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        let decode = Decode(match tag {
            Opcode::PNGU | Opcode::PNGR => |p| Incoming::unpack(p).map(drop),
            Opcode::KPAL => |p| Slot::unpack(p).map(drop),
            _ => return Ok(()),
        });
        decode.apply(packet)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    player: u8,
    sequence: u32,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PNGR)]
#[opcode(Text(Opcode::PNGR.into()))]
#[bw(big)]
struct Outgoing {
    player: u8,
    sequence: u32,
}

struct Probe;

#[async_trait]
impl PacketHandler for Probe {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if let Some(probe) = frame::unpack(packet, Incoming::unpack)?
            && probe.player == 0
            && let Some(session) = context.write().await.get_mut::<Session>()
            && let Some(player) = session.player()
        {
            // PNGR echoes the probe sequence. The surrounding SAFE sequence
            // belongs to the client and is allocated independently.
            let pong = Outgoing {
                player,
                sequence: probe.sequence,
            }
            .pack()?;
            return Ok(vec![HandlerOutput::Packets(vec![
                session.safe(pong, Instant::now())?,
            ])]);
        }
        Ok(vec![])
    }
}
