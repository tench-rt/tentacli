use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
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
            if let Some(ty) = incoming.item_type.filter(|n| *n != 0) {
                row["item_name"] = catalog::item(ty).into();
            }
            world.update(Key::Entity(incoming.entity_id), row);
        })
        .await
    }
}
