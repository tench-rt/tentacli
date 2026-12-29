use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;

// SetTeamCallPacket changes tile ownership without replacing its inventory or health.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Building at a packed tile position. X is the high 16 bits, Y the low 16.
    // TypeIO.writeBuilding uses -1 for no building.
    tile: u32,
    // New owning team for the existing building.
    team: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let t = Incoming::unpack(packet)?;
        super::changes::change(packet, context, t.tile, None, false).await
    }
}
