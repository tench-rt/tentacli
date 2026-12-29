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
    // The low two slots hold hats. Slots 2 and 3 hold their dyes.
    player_slot: u8,
    entity_id: i32,
    slot: u8,
    item_type: i16,
    stack: u16,
    prefix: u8,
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
            if incoming.slot < 4 {
                Display::HatRack.set_slot(
                    world,
                    incoming.entity_id,
                    row,
                    usize::from(incoming.slot),
                    incoming.item_type,
                );
            } else {
                world.reference(Key::Entity(incoming.entity_id), row);
            }
        })
        .await
    }
}
