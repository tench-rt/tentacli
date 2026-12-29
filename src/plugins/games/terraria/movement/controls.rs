use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_slot: u8,
    // Up/down/left/right, jump, use item, face right, dash (low to high).
    controls: u8,
    // Pulley and direction, velocity present, vortex, normal gravity,
    // shield, ghost, mounted. Missing velocity means stationary.
    movement: u8,
    // Hover, vault, sitting, DD2 win, two petting bits, return point, hover down.
    actions: u8,
    // Sleep, auto-reuse, hold down, operate entity, use tile, camera, use success, light.
    state: u8,
    selected_slot: u8,
    // Top left in pixels; +X right, +Y down. Velocity is pixels per tick.
    x: f32,
    y: f32,
    #[br(if(movement & 4 != 0))]
    velocity_x: Option<f32>,
    #[br(if(movement & 4 != 0))]
    velocity_y: Option<f32>,
    #[br(if(movement & 128 != 0))]
    mount: Option<u16>,
    // Potion of Return origin and destination, both in world pixels.
    #[br(if(actions & 64 != 0))]
    return_origin: Option<[f32; 2]>,
    #[br(if(actions & 64 != 0))]
    return_home: Option<[f32; 2]>,
    #[br(if(state & 32 != 0))]
    camera: Option<[f32; 2]>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            if incoming.velocity_x.is_none() {
                row["velocity_x"] = 0.into();
                row["velocity_y"] = 0.into();
            }
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
