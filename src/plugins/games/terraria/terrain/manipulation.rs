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
    // MessageBuffer.GetData(17) overloads the fourth field. It carries a
    // type ID for placement/replacement, a slope code for 14, and a failure
    // flag for removal. A failed strike must not remove the inspected tile.
    action: u8,
    tile_x: i16,
    tile_y: i16,
    value: i16,
    style: u8,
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
                0 | 4 | 20 => world.remove(key, row, true),
                1 | 21 => {
                    let ty = incoming.value as u16;
                    row["tile_type"] = ty.into();
                    row["name"] = format!("{} at ({x}, {y})", catalog::tile(ty)).into();
                    world.update(key, row);
                }
                2 => {
                    row["wall_type"] = serde_json::Value::Null;
                    row["wall_name"] = serde_json::Value::Null;
                    if world
                        .get(key)
                        .is_some_and(|tile| tile["tile_type"].is_number())
                    {
                        world.update(key, row);
                    } else {
                        world.remove(key, row, true);
                    }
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
