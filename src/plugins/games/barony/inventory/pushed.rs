use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::Fixed;
use crate::plugins::games::barony::frame;

// Ghost pushes and attraction update items in 1/32 world units. Only
// attraction carries a second UID, the entity the item follows.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Moving ground item whose motion is being reset.
    uid: u32,
    // New world position in 1/32 units. Z measures vertical displacement.
    x: Fixed<i16, 32>,
    y: Fixed<i16, 32>,
    z: Fixed<i16, 32>,
    // Velocity along X, Y and Z in 1/32 world units per tick.
    vel_x: Fixed<i16, 32>,
    vel_y: Fixed<i16, 32>,
    vel_z: Fixed<i16, 32>,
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
