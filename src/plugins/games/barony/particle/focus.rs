use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

// Unlike SPPL, net.cpp reads unsigned 1/32 positions and 1/256 direction.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Entity reference passed to spawnFociGib alongside the explicit spawn position.
    uid: u32,
    x: Fixed<u16, 32>,
    y: Fixed<u16, 32>,
    z: Fixed<u16, 32>,
    // Horizontal launch angle in steps of 1/256 radian.
    direction: Fixed<u16, 256>,
    // Graphic of the launched fragment.
    particle_sprite: u16,
    // Random seed passed to the fragment spawner for reproducible variation.
    seed: u32,
    // Additional launch speed, encoded with eight fractional bits.
    velocity_bonus: Fixed<u16, 256>,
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
