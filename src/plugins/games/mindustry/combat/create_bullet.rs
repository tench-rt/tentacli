use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// CreateBulletCallPacket sends the shot angle in degrees and speed and lifetime as multipliers.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // BulletType content index describing projectile behavior. It is shared by all shots of
    // this type.
    bullet: u16,
    // Team that owns the projectile for hit filtering.
    team: u8,
    // Launch point in world units, with eight units per tile.
    x: f32,
    y: f32,
    // Heading in degrees. Zero points along positive X.
    angle: f32,
    // Damage argument passed to the bullet type at creation.
    damage: f32,
    // Multiplier for the base projectile speed. 1 preserves normal speed.
    velocity_scale: f32,
    // Multiplier for flight duration. Speed and lifetime together determine the travel
    // distance.
    lifetime_scale: f32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        Incoming::unpack(packet)?;
        decode::describe(packet, context, None).await
    }
}
