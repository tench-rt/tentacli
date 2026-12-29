use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// PMAP addresses minimap tiles with one byte per axis.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ping {
    // Originating lobby slot, used to identify the player marker.
    player: u8,
    tile_x: u8,
    tile_y: u8,
    // MinimapPing::PingType. Zero is an ordinary ping, one marks a death.
    ping_type: u8,
    // Boolean radiusPing in interface.hpp. Any nonzero value enables the circle overlay.
    radius: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Ping::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Ping::unpack)?;
    Ok(())
}
