use async_trait::async_trait;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Fields;
use crate::plugins::games::terraria::objects::{self, Key};

// PC 329 PlayerBuffs has no count. Zero terminates the list of active
// BuffIDs. Per-player buff durations do not travel in this message.

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let slot: u8 = fields.field("player_slot")?;
        let mut buffs = Vec::new();
        loop {
            let path = format!("buffs/{}/buff_type", buffs.len());
            let ty: u16 = fields.field(&path)?;
            if ty == 0 {
                fields.offsets.remove(&path);
                break;
            }
            buffs.push(json!({"buff_type":ty,"buff_name":catalog::buff(ty)}));
        }
        packet.set_offset_info(fields.finish()?);
        packet.set_json(serialize_packet_json(
            &json!({"player_slot":slot,"buffs":buffs}),
        )?);
        objects::record(packet, context, |world, row| {
            world.update(Key::Player(slot), row)
        })
        .await
    }
}
