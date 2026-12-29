use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::Value;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key, World};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // MessageBuffer.GetData(17) overloads the fourth field. It carries a
    // type ID for placement/replacement, a slope code for 14, and a failure
    // flag for removal. A failed strike must not remove the inspected tile.
    action: u8,
    tile_x: i16,
    tile_y: i16,
    value: i16,
    style: u8,
}

impl Incoming {
    fn break_layer(&self, world: &mut World, key: Key, row: &mut Value) {
        // MessageBuffer case 17 changes one layer. AreaTileChange describes
        // both layers in a single cell, so an intact layer keeps the same pin.
        let id = world.id(key);
        let Some(cell) = world.objects.get_mut(&id) else {
            return world.remove(key, row, true);
        };
        let masks = if self.action == 2 && cell["tile_type"].is_number() {
            cell["wall_type"] = Value::Null;
            cell["wall_name"] = Value::Null;
            cell["wall_paint"] = Value::Null;
            // Wall present, wall paint, fullbright and invisible wall.
            [0x04, 0x08, 0x0a]
        } else if self.action != 2
            && cell["wall_type"].is_number()
            && let Some(wall) = cell["wall_name"].as_str()
        {
            row["name"] = format!("{wall} wall at ({}, {})", self.tile_x, self.tile_y).into();
            for field in ["tile_type", "frame", "paint", "tile_paint"] {
                if let Some(value) = cell.get_mut(field) {
                    *value = Value::Null;
                }
            }
            // Active, half brick, actuator and inactive; tile paint and slope;
            // fullbright and invisible tile. Leave wiring and liquid untouched.
            [0xe1, 0x74, 0x05]
        } else {
            return world.remove(key, row, true);
        };
        // Only the stored area snapshot has these bits. They have no byte
        // ranges in the manipulation packet.
        for (field, mask) in ["flags", "extra", "coatings"].into_iter().zip(masks) {
            if let Some(bits) = cell[field].as_u64() {
                cell[field] = (bits & !mask).into();
            }
        }
        world.update(key, row);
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
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            let (x, y) = (incoming.tile_x, incoming.tile_y);
            let key = Key::Tile(x, y);
            let action = [
                "Break tile",
                "Place tile",
                "Break wall",
                "Place wall",
                "Break without drop",
                "Place red wire",
                "Remove red wire",
                "Hammer tile",
                "Place actuator",
                "Remove actuator",
                "Place blue wire",
                "Remove blue wire",
                "Place green wire",
                "Remove green wire",
                "Slope tile",
                "Frame track",
                "Place yellow wire",
                "Remove yellow wire",
                "Trigger logic gate",
                "Actuate tile",
                "Check tile break",
                "Replace tile",
                "Replace wall",
                "Pound tile",
            ];
            row["opcode_meaning"] = action
                .get(usize::from(incoming.action))
                .copied()
                .unwrap_or("Tile change")
                .into();
            match incoming.action {
                0 | 2 | 4 | 20 if incoming.value == 1 => {
                    row["failed"] = true.into();
                    world.reference(key, row);
                }
                0 | 2 | 4 | 20 => incoming.break_layer(world, key, row),
                1 | 21 => {
                    let ty = incoming.value as u16;
                    row["tile_type"] = ty.into();
                    row["name"] = format!("{} at ({x}, {y})", catalog::tile(ty)).into();
                    world.update(key, row);
                }
                3 | 22 => {
                    let ty = incoming.value as u16;
                    row["wall_type"] = ty.into();
                    row["wall_name"] = catalog::wall(ty).into();
                    if world
                        .get(key)
                        .is_none_or(|tile| tile["tile_type"].is_null())
                    {
                        row["name"] = format!("{} wall at ({x}, {y})", catalog::wall(ty)).into();
                    }
                    world.update(key, row);
                }
                _ => world.update(key, row),
            }
        })
        .await
    }
}
