use anyhow::{Context, Result};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::world::World;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct HiddenEntities {
    // Number of sync IDs in this IntSeq. Its length is a 32-bit word, unlike the short count
    // in entitySnapshot.
    #[br(assert(count <= 16384))]
    count: u32,
    // Objects leaving visibility for the current team. They can appear again when revealed.
    #[br(count = count)]
    ids: Vec<u32>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        // Fog of war hides entities from this team without destroying them.
        let incoming = HiddenEntities::unpack(packet)?;
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut rows = vec![];
        let mut offsets = std::mem::take(&mut packet.metadata.offsets_info);
        for (i, id) in incoming.ids.iter().enumerate() {
            let mut row = json!({"object_id": id, "change": "hidden"});
            objects::observe(world, &mut row);
            rows.push(row);
            if let Some(offset) = offsets.remove(&format!("ids/{i}")) {
                offsets.insert(format!("entities/{i}/object_id"), offset);
            }
        }
        packet.set_offset_info(offsets);
        packet.set_json(serialize_packet_json(
            &json!({"count":incoming.count,"entities":rows}),
        )?);
        Ok(vec![objects::update(rows)])
    }
}
