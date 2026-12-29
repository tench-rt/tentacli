use anyhow::{Context, Result};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use super::{read_base, read_extra};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::{Fields, Snapshot};
use crate::plugins::games::mindustry::inventory::resources;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Block {
    // Position of the synchronized building, packed as X in the high half and Y in the low
    // half.
    tile: u32,
    // Type of building at this tile. It selects how to parse the bytes after the common
    // Building.writeBase fields.
    block: u16,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let header = Snapshot::read_header(&mut fields)?;
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut data = serde_json::to_value(&header)?;
        let mut rows = vec![];
        for i in 0..header.count {
            let prefix = format!("buildings/{i}/");
            let block = fields.record::<Block>(&prefix)?;
            let mut row = serde_json::to_value(&block)?;
            read_base(&mut fields, &prefix, &mut row, world, block.block)?;
            objects::building(&mut row, block.tile);
            let complete = read_extra(&mut fields, &prefix, &mut row, world, block.block, 0)?;
            resources::snapshot(&mut row, "BLOCK_SNAPSHOT");
            // A UDP reply can arrive after a reliable removal or replacement. As in
            // NetClient.blockSnapshot, never let an obsolete block reclaim that tile.
            if world.player_id.is_some() && world.terrain.block(block.tile) != Some(block.block) {
                row["stale"] = true.into();
                row["change"] = "unchanged".into();
            } else {
                objects::observe(world, &mut row);
            }
            rows.push(row);
            if !complete {
                data["unparsed_bytes"] = fields.remaining().into();
                break;
            }
        }
        data["buildings"] = json!(rows);
        packet.set_offset_info(fields.offsets);
        packet.set_json(serialize_packet_json(&data)?);
        Ok(vec![objects::update(rows)])
    }
}
