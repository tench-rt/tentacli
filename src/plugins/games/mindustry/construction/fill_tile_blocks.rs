use anyhow::Context;
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::Value;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::world::World;
use crate::plugins::games::mindustry::{building, decode, objects};

// FillTileBlocksCallPacket describes the area by corners. SetMapArea uses width and height.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // First corner in tile coordinates. The second corner is inclusive on both axes
    // (Tile.java).
    x: i32,
    y: i32,
    x2: i32,
    y2: i32,
    // Replacement block type for the entire rectangle.
    block: u16,
    // Server-assigned team ID for the new block.
    team: u8,
}

impl Incoming {
    fn changes(&self, world: &World, limit: usize) -> (Vec<Value>, usize) {
        let mut rows = vec![];
        let mut added = 0usize;
        for tile in world.terrain.positions(self.x, self.y, self.x2, self.y2) {
            // Always retire the old building and its stack IDs, even on a large clear.
            if !world.objects.contains_key(&objects::building_id(tile)) {
                if self.block == 0 {
                    continue;
                }
                added += 1;
                if added > limit {
                    continue;
                }
            }
            rows.push(building::tile_change(
                world,
                tile,
                Some(self.block),
                self.team,
            ));
        }
        (rows, added.saturating_sub(limit))
    }
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let update = Incoming::unpack(packet)?;
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut data = decode::fields(packet, world, None)?;
        // A 19-byte rectangle can cover the entire map. Limit new object rows to
        // one SetTileBlocks batch locally. Preserve the full terrain and existing IDs.
        let (rows, terrain_only) = update.changes(world, usize::from(u16::MAX));
        if terrain_only > 0 {
            data["terrain_only_tiles"] = terrain_only.into();
        }
        data["buildings"] = Value::Array(rows);
        packet.set_json(serialize_packet_json(&data)?);
        Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
            Some(Box::new(move |ctx| {
                if let Some(world) = ctx.get_mut::<World>() {
                    // Static terrain from the map stream need not have an object row.
                    if update.block == 0 || terrain_only > 0 {
                        world
                            .terrain
                            .fill(update.x, update.y, update.x2, update.y2, |tile| {
                                tile.block = update.block;
                            });
                    }
                    if let Some(rows) = data["buildings"].as_array() {
                        for row in rows {
                            objects::apply(world, row);
                        }
                    }
                }
            })),
        )])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::mindustry::fields::Fields;
    use crate::plugins::games::mindustry::world::Terrain;

    #[test]
    fn mindustry_fill_budget_keeps_replacements_after_new_tiles() -> anyhow::Result<()> {
        // Four tiles in one column. The last already holds a building.
        let mut fields = Fields::new(&[0, 1, 0, 0, 3]);
        let mut world = World {
            terrain: Terrain::read(&mut fields, 1, 4)?,
            ..World::default()
        };
        let existing = building::tile_change(&world, 3, Some(8), 1);
        objects::apply(&mut world, &existing);
        let update = Incoming {
            x: 0,
            y: 0,
            x2: 0,
            y2: 3,
            block: 9,
            team: 2,
        };
        let (rows, omitted) = update.changes(&world, 1);
        assert_eq!(omitted, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["tile"], 0);
        assert_eq!(rows[1]["tile"], 3);
        assert_eq!(rows[1]["block"], 9);
        Ok(())
    }
}
