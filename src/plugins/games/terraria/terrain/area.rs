use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Fields;
use crate::plugins::games::terraria::objects::{Key, World};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Area {
    // MessageBuffer case 20 traverses X outside Y, unlike a tile section.
    tile_x: i16,
    tile_y: i16,
    width: u8,
    height: u8,
    change_type: u8,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Cell {
    // Active, unused, wall, liquid, red wire, half brick, actuator, inactive.
    flags: u8,
    // Blue/green wire, tile/wall paint present, three slope bits, yellow wire.
    extra: u8,
    // Fullbright tile/wall (0/1) and invisible tile/wall (2/3).
    coatings: u8,
    #[br(if(extra & 4 != 0))]
    paint: Option<u8>,
    #[br(if(extra & 8 != 0))]
    wall_paint: Option<u8>,
    #[br(if(flags & 1 != 0))]
    tile_type: Option<u16>,
    #[br(if(tile_type.is_some_and(super::types::has_frame)))]
    frame: Option<[i16; 2]>,
    #[br(if(flags & 4 != 0))]
    wall_type: Option<u16>,
    #[br(if(flags & 8 != 0))]
    amount: Option<u8>,
    #[br(if(flags & 8 != 0))]
    liquid_type: Option<u8>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let area: Area = fields.record("")?;
        let count = usize::from(area.width) * usize::from(area.height);
        anyhow::ensure!(
            count <= fields.remaining() / 3,
            "Truncated Terraria tile area"
        );
        let mut data = serde_json::to_value(&area)?;
        let mut cells = Vec::with_capacity(count);
        for dx in 0..area.width {
            for dy in 0..area.height {
                let cell: Cell = fields.record(&format!("tiles/{}/", cells.len()))?;
                let x = area
                    .tile_x
                    .checked_add(i16::from(dx))
                    .ok_or_else(|| anyhow::anyhow!("Tile X overflow"))?;
                let y = area
                    .tile_y
                    .checked_add(i16::from(dy))
                    .ok_or_else(|| anyhow::anyhow!("Tile Y overflow"))?;
                let mut row = serde_json::to_value(&cell)?;
                row["tile_x"] = x.into();
                row["tile_y"] = y.into();
                if let Some(ty) = cell.tile_type {
                    row["name"] = format!("{} at ({x}, {y})", catalog::tile(ty)).into();
                }
                // This is a complete cell snapshot. A missing wall must also
                // replace the previous wall label when merging into a card.
                let wall = cell.wall_type.map(catalog::wall);
                if cell.tile_type.is_none()
                    && let Some(name) = &wall
                {
                    row["name"] = format!("{name} wall at ({x}, {y})").into();
                }
                row["wall_name"] = wall.into();
                cells.push((Key::Tile(x, y), row));
            }
        }
        packet.set_offset_info(fields.finish()?);
        {
            let mut ctx = context.write().await;
            let world = ctx.entry::<World>().or_default();
            for (key, row) in &mut cells {
                if row["tile_type"].is_null() && row["wall_type"].is_null() {
                    if world.get(*key).is_some() {
                        world.remove(*key, row, false);
                    } else {
                        world.reference(*key, row);
                    }
                } else {
                    world.update(*key, row);
                }
            }
            crate::client::plugin::notify_observer(super::super::PLUGIN_LABEL, &ctx);
        }
        data["tiles"] = cells.into_iter().map(|(_, row)| row).collect();
        packet.set_json(serialize_packet_json(&data)?);
        Ok(vec![])
    }
}
