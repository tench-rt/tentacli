use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// TELE specifies a tile and whole degrees. ENTU angles use fixed-point radians.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Destination cell. The client places the player at (tile * 16 + 8) on each axis.
    tile_x: u8,
    tile_y: u8,
    // Absolute horizontal facing after the teleport. net.cpp multiplies by pi / 180.
    yaw_degrees: i16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}
