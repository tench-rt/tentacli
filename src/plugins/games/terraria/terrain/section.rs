use anyhow::ensure;
use async_trait::async_trait;
use binrw::BinRead;
use flate2::read::DeflateDecoder;
use serde::Serialize;
use serde_json::{Value, json};
use std::io::Read;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::{Fields, Text};
use crate::plugins::games::terraria::furniture::read_entity;
use crate::plugins::games::terraria::objects::{Key, World};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Header {
    // DecompressTileBlock_Inner scans rows from the top left. One section
    // spans at most Main.sectionWidth × Main.sectionHeight (200 × 150).
    tile_x: i32,
    tile_y: i32,
    width: u16,
    height: u16,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Chest {
    chest_slot: u16,
    tile_x: i16,
    tile_y: i16,
    chest_name: Text,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Sign {
    sign_slot: u16,
    tile_x: i16,
    tile_y: i16,
    text: Text,
}

// Section tiles use chained flag bytes and horizontal run-length encoding,
// unlike AreaTileChange, which transmits three flags for every cell.
fn tiles(fields: &mut Fields<'_>, count: usize) -> anyhow::Result<Value> {
    let start = fields.pos();
    let mut left = count;
    let mut runs = 0;
    let mut solid = 0;
    let mut liquid = 0;
    let mut walls = 0;
    let input = &mut fields.input;
    while left != 0 {
        let first = u8::read_le(input)?;
        let second = if first & 1 != 0 {
            u8::read_le(input)?
        } else {
            0
        };
        let third = if second & 1 != 0 {
            u8::read_le(input)?
        } else {
            0
        };
        if third & 1 != 0 {
            // Coating bits change appearance but add no further fields.
            let _coatings = u8::read_le(input)?;
        }
        let block = first & 2 != 0;
        let wall = first & 4 != 0;
        let fluid = first & 24 != 0;
        if block {
            let ty = if first & 32 != 0 {
                u16::read_le(input)?
            } else {
                u16::from(u8::read_le(input)?)
            };
            if super::types::has_frame(ty) {
                let _frame = <[i16; 2]>::read_le(input)?;
            }
            if third & 8 != 0 {
                let _paint = u8::read_le(input)?;
            }
        }
        if wall {
            let _wall_low = u8::read_le(input)?;
            if third & 16 != 0 {
                let _wall_paint = u8::read_le(input)?;
            }
        }
        if fluid {
            let _amount = u8::read_le(input)?;
        }
        // The high wall byte follows the liquid amount, not the low byte.
        if third & 64 != 0 {
            let _wall_high = u8::read_le(input)?;
        }
        let repeats = match first >> 6 {
            0 => 0,
            1 => usize::from(u8::read_le(input)?),
            _ => usize::try_from(i16::read_le(input)?)?,
        };
        let len = repeats + 1;
        ensure!(len <= left, "Tile run overruns Terraria section");
        left -= len;
        runs += 1;
        if block {
            solid += len;
        }
        if fluid {
            liquid += len;
        }
        if wall {
            walls += len;
        }
    }
    // Do not materialize 30,000 object cards during every section download.
    // Individual changes arrive later with their own exact per-tile offsets.
    fields.span("tile_data", start);
    Ok(json!({"runs":runs,"blocks":solid,"walls":walls,"liquids":liquid}))
}

fn decode(fields: &mut Fields<'_>) -> anyhow::Result<Value> {
    let header: Header = fields.record("")?;
    ensure!(
        (1..=200).contains(&header.width) && (1..=150).contains(&header.height),
        "Invalid Terraria section dimensions"
    );
    let mut data = serde_json::to_value(&header)?;
    data["tile_data"] = tiles(
        fields,
        usize::from(header.width) * usize::from(header.height),
    )?;
    let count = fields.field::<u16>("chest_count")?;
    data["chest_count"] = count.into();
    let mut chests = Vec::new();
    for i in 0..count {
        let chest: Chest = fields.record(&format!("chests/{i}/"))?;
        let mut row = serde_json::to_value(&chest)?;
        if !chest.chest_name.0.trim().is_empty() {
            row["name"] = chest.chest_name.0.into();
        }
        chests.push(row);
    }
    data["chests"] = Value::Array(chests);
    let count = fields.field::<u16>("sign_count")?;
    data["sign_count"] = count.into();
    let mut signs = Vec::new();
    for i in 0..count {
        let sign: Sign = fields.record(&format!("signs/{i}/"))?;
        let mut row = serde_json::to_value(&sign)?;
        if let Some(first) = sign.text.0.lines().next().filter(|s| !s.trim().is_empty()) {
            row["name"] = format!("Sign: {}", first.chars().take(64).collect::<String>()).into();
        }
        signs.push(row);
    }
    data["signs"] = Value::Array(signs);
    let count = fields.field::<u16>("entity_count")?;
    data["entity_count"] = count.into();
    let mut entities = Vec::new();
    for i in 0..count {
        entities.push(read_entity(fields, &format!("entities/{i}/"), None)?);
    }
    data["entities"] = Value::Array(entities);
    Ok(data)
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // PC 329 CompressTileBlock uses raw deflate without a compression tag.
        // Cap expansion locally, well above the size of one ordinary section.
        const LIMIT: u64 = 2 * 1024 * 1024;
        let mut body = Vec::new();
        DeflateDecoder::new(packet.content.body.as_slice())
            .take(LIMIT + 1)
            .read_to_end(&mut body)?;
        ensure!(
            body.len() as u64 <= LIMIT,
            "Terraria section exceeds local size limit"
        );
        let mut fields = Fields::new(&body);
        let mut data = decode(&mut fields)?;
        packet.set_offset_info(fields.finish()?);
        packet.set_body(body);
        packet.metadata.decompressed = true;
        {
            let mut ctx = context.write().await;
            let world = ctx.entry::<World>().or_default();
            for group in ["chests", "signs", "entities"] {
                if let Some(rows) = data[group].as_array_mut() {
                    for row in rows {
                        let key = match group {
                            "chests" => {
                                Key::Chest(serde_json::from_value(row["chest_slot"].clone())?)
                            }
                            "signs" => Key::Sign(serde_json::from_value(row["sign_slot"].clone())?),
                            _ => Key::Entity(serde_json::from_value(row["entity_id"].clone())?),
                        };
                        world.update(key, row);
                    }
                }
            }
            crate::client::plugin::notify_observer(super::super::PLUGIN_LABEL, &ctx);
        }
        packet.set_json(serialize_packet_json(&data)?);
        Ok(vec![])
    }
}
