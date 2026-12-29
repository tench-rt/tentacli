use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::{Fixed, HexTail};
use crate::plugins::games::barony::frame;

// Server ENTU, v5.0.2. See sendEntityUDP in net.cpp and the flag indices in entity.hpp.
// Fixed<T, N> divides the stored integer by N for display.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Stable reference for later movement, flag changes and deletion on this level.
    uid: u32,
    // Model or sprite index. Multiple entities can share the same appearance.
    sprite: u16,
    // World position. One map tile spans 16 units in X and Y. Z is the vertical offset.
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    z: Fixed<i16, 32>,
    // Collision box half-widths along X and Y, in world units.
    size_x: i8,
    size_y: i8,
    // Visual scale along each model axis. A raw 128 means the original size.
    scale_x: Fixed<u8, 128>,
    scale_y: Fixed<u8, 128>,
    scale_z: Fixed<u8, 128>,
    // Heading in the horizontal plane. All three angles are in 1/256 radian steps.
    yaw: Fixed<i16, 256>,
    // Tilt up or down relative to the horizontal plane.
    pitch: Fixed<i16, 256>,
    // Bank about the forward axis, like leaning left or right.
    roll: Fixed<i16, 256>,
    // Local offset of the model pivot for rotation, in 1/8 unit steps.
    focal_x: Fixed<i8, 8>,
    focal_y: Fixed<i8, 8>,
    focal_z: Fixed<i8, 8>,
    // Behavior-specific skill[2]. Players store their slot here. For a death ghost, bits 0–7
    // hold the slot, 8–15 the special state and 16–31 skill[10].
    skill_2: u32,
    // Each byte starts with its lowest numbered flag in bit 0. Global indices 1–7 are BRIGHT,
    // INVISIBLE, NOUPDATE, UPDATENEEDED, GENIUS, OVERDRAW and SPRITE. Index 0 has no
    // named constant in v5.0.2 entity.hpp.
    flags_0_7: u8,
    // 8–12 select BLOCKSIGHT, BURNING, BURNABLE, UNCLICKABLE and PASSABLE. 14–15 are
    // behavior-specific USERFLAG1 and USERFLAG2. Index 13 is unnamed.
    flags_8_15: u8,
    // Server simulation tick at send time. Compare modulo 2^32 to reject stale updates.
    server_ticks: u32,
    // Velocity vector in world units per tick. X/Y describe horizontal motion, Z vertical
    // motion. Raw 32 means one unit per tick.
    vel_x: Fixed<i16, 32>,
    vel_y: Fixed<i16, 32>,
    vel_z: Fixed<i16, 32>,
    // v5.0.2 writes this byte after velocity. Bits 0–4 are INVISIBLE_DITHER, NOCLIP_WALLS,
    // NOCLIP_CREATURES, ENTITY_SKIP_CULLING and STASIS_DITHER. Bits 5–7 are unnamed.
    flags_16_23: u8,
    // Any bytes past the 47-byte ENTU frame (tag included) have no assigned layout here.
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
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
