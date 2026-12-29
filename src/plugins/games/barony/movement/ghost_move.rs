use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::Correction;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

// Only GMOV carries the extra ghost flags byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    // Sending player slot. The host checks both level fields before applying movement.
    player: u8,
    level: u8,
    // Horizontal position in 1/32 world units. Each map tile covers 16 units.
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    // Horizontal velocity per tick, with 128 counts per world unit (ENTU uses 32).
    vel_x: Fixed<i16, 128>,
    vel_y: Fixed<i16, 128>,
    // Heading in the map plane, in steps of 1/128 radian.
    yaw: Fixed<i16, 128>,
    // Vertical look angle at the same precision.
    pitch: Fixed<i16, 128>,
    // Selects the secret branch of the dungeon at this level number.
    secret_level: u8,
    // actplayer.cpp sets bit 0 for the bounce animation and bit 1 when the ghost camera is
    // deactivated.
    ghost_flags: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Correction::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}
