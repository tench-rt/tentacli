use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::types::Display;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Commands 0/1/3 change gear, dye or misc. Command 2 carries only a pose.
    player_slot: u8,
    entity_id: i32,
    slot: u8,
    command: u8,
    #[br(if(command == 2))]
    pose: Option<u8>,
    #[br(if(command != 2))]
    item_type: Option<i16>,
    #[br(if(command != 2))]
    stack: Option<u16>,
    #[br(if(command != 2))]
    prefix: Option<u8>,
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
            world.participant(Key::Player(incoming.player_slot), row);
            let display = Display::Mannequin;
            let entity = incoming.entity_id;
            if let Some(pose) = incoming.pose {
                display.card(world, entity, row)["pose"] = pose.into();
                return;
            }
            // ReadData indexes each collection separately. Keep the same
            // ordering as the two nine-slot arrays and misc in ReadExtraData.
            let slot = usize::from(incoming.slot);
            let index = match incoming.command {
                0 if slot < 9 => slot,
                1 if slot < 9 => 9 + slot,
                3 if slot == 0 => 18,
                _ => return world.reference(Key::Entity(entity), row),
            };
            if let Some(ty) = incoming.item_type {
                display.set_slot(world, entity, row, index, ty);
            }
        })
        .await
    }
}
