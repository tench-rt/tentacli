use async_trait::async_trait;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Fields;
use crate::plugins::games::terraria::objects::{self, Key};

// NPCBuffs interleaves each nonzero BuffID with a duration in ticks.
// The terminating zero has no duration and must not consume two extra bytes.

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let slot = u8::try_from(fields.field::<u16>("npc_slot")?)?;
        let mut buffs = Vec::new();
        loop {
            let path = format!("buffs/{}/buff_type", buffs.len());
            let ty: u16 = fields.field(&path)?;
            if ty == 0 {
                fields.offsets.remove(&path);
                break;
            }
            let duration: u16 = fields.field(&format!("buffs/{}/ticks", buffs.len()))?;
            buffs.push(json!({"buff_type":ty,"buff_name":catalog::buff(ty),"ticks":duration}));
        }
        packet.set_offset_info(fields.finish()?);
        packet.set_json(serialize_packet_json(
            &json!({"npc_slot":slot,"buffs":buffs}),
        )?);
        objects::record(packet, context, |world, row| {
            world.update(Key::Npc(slot), row)
        })
        .await
    }
}
