use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// SPPL swaps the optional word order and uses unscaled world positions.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Spawn point for the effect, with Z giving its height.
    x: i16,
    y: i16,
    z: i16,
    // SPPL effect selector. It determines which optional arguments are used.
    particle_type: u8,
    // Index of the graphic used by this effect.
    particle_sprite: u16,
    // Lifetime parameter passed to the selected effect routine.
    duration: u32,
    // Additional type-specific argument at byte 17.
    optional_data: u32,
    // Last word of SPPL. Treat it as a target only if this effect references an entity.
    optional_uid: u32,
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
