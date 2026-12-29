use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// EffectCallPacket2 appends TypeIO object data after the RGBA color.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Effect {
    // Effect registry index used to choose the client animation.
    effect: u16,
    // Origin in world coordinates, eight units per tile.
    x: f32,
    y: f32,
    // Angle in degrees for directional effects. Other effects can reuse this parameter.
    rotation: f32,
    // Tint packed as R, G, B, A from the most significant byte down.
    color: u32,
}
