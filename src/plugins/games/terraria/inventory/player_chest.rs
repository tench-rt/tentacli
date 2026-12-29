use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Server response for the local player. Slot -1 closes the chest.
    // The character count flags a name, which still has its own UTF-8 length.
    chest_index: i16,
    tile_x: i16,
    tile_y: i16,
    name_length: u8,
    #[br(if((1..=20).contains(&name_length)))]
    chest_name: Option<Text>,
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
            if let Ok(slot) = u16::try_from(incoming.chest_index) {
                if let Some(name) = incoming.chest_name {
                    row["name"] = name.0.into();
                }
                world.update(Key::Chest(slot), row);
            }
        })
        .await
    }
}
