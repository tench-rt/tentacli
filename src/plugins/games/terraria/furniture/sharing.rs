use async_trait::async_trait;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Fields;
use crate::plugins::games::terraria::objects::{self, Key};

// PC 329 TileEntitySharing carries the entity ID even on removal.

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let id = fields.field::<i32>("entity_id")?;
        let present = fields.field::<u8>("present")?;
        let mut data = if present != 0 {
            super::types::read_entity(&mut fields, "", Some(id))?
        } else {
            json!({"entity_id":id})
        };
        data["present"] = present.into();
        packet.set_offset_info(fields.finish()?);
        packet.set_json(serialize_packet_json(&data)?);
        objects::record(packet, context, |world, row| {
            if present != 0 {
                world.update(Key::Entity(id), row);
            } else {
                world.remove(Key::Entity(id), row, true);
            }
        })
        .await
    }
}
