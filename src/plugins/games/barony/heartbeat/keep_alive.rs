use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;
use crate::plugins::games::barony::lobby::Slot;
use crate::plugins::games::barony::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(KPAL)]
#[opcode(Text(Opcode::KPAL.into()))]
#[bw(big)]
struct KeepAlive {
    // Lobby slot reporting liveness. KPAL carries no timestamp or round-trip measurement.
    player: u8,
}

pub(in crate::plugins::games::barony) fn request(player: u8) -> anyhow::Result<Packet> {
    KeepAlive { player }.pack()
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Slot::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Slot::unpack)?;
    Ok(())
}
