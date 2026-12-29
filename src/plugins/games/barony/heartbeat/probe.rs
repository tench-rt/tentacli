use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;
use std::time::Instant;

use super::types::Probe;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::Session;
use crate::plugins::games::barony::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PNGR)]
#[opcode(Text(Opcode::PNGR.into()))]
#[bw(big)]
struct Outgoing {
    // Slot originating this latency probe.
    player: u8,
    // Probe number matched against PNGR. Elapsed time is measured locally.
    sequence: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if let Some(probe) = frame::unpack(packet, Probe::unpack)?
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

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Probe::unpack)?;
    Ok(())
}
