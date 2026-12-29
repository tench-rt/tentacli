use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Slot that issued the radial-menu callout.
    player: u8,
    // World entity being pointed at. A tile target uses the longer layout.
    uid: u32,
    // CalloutCommand from interface.hpp, for example 0 = look, 1 = help, 7 = move.
    command: u8,
    // CalloutHelpFlags bits 0..5 pair food and blood for each hunger stage. Bits 6..9 mean
    // critical steam, low HP, critical HP and negative effects.
    help_flags: u32,
}

// A zero UID in the longer form selects the center of the given tile.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct TileCallout {
    // Slot that issued the radial-menu callout.
    player: u8,
    // Zero switches the target to the final two grid coordinates.
    uid: u32,
    // CalloutCommand from interface.hpp, for example 0 = look, 1 = help, 7 = move.
    command: u8,
    // CalloutHelpFlags bits 0..5 pair food and blood for each hunger stage. Bits 6..9 mean
    // critical steam, low HP, critical HP and negative effects.
    help_flags: u32,
    // Map cell used for the marker. Its world center is tile * 16 + 8 on each axis.
    tile_x: u16,
    tile_y: u16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, |body| {
            if body.content.body.len() == 14 {
                TileCallout::unpack(body).map(drop)
            } else {
                Incoming::unpack(body).map(drop)
            }
        })?;
        Ok(vec![])
    }
}
