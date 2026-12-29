use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::decode;

// LogicExplosionCallPacket writes four independent boolean bytes after the damage.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Source team passed to Damage.damage for allied-target filtering.
    team: u8,
    // Blast center in world units.
    x: f32,
    y: f32,
    // Blast radius in the same world units as the center coordinates.
    radius: f32,
    // Base damage passed to Damage.damage by LExecutor.logicExplosion.
    damage: f32,
    // Include flying targets.
    air: u8,
    // Include ground targets.
    ground: u8,
    // Select the piercing damage path through intervening blocks.
    pierce: u8,
    // Show the visual blast in addition to applying damage.
    effect: u8,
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
