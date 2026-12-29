//! TypeIO.writeObject, used by build configurations and several game RPCs.

use anyhow::{Result, ensure};
use serde_json::{Value, json};

use super::fields::{Fields, Text};
use super::objects::building_id;
use super::world::World;
use crate::client::prelude::*;

// Both content references and research nodes include a ContentType byte.
// The same ID can denote an item in a sorter or a liquid in a liquid source.
pub(super) fn read(fields: &mut Fields<'_>, key: &str, world: &World) -> Result<Value> {
    object(fields, key, world, 0)
}

fn object(fields: &mut Fields<'_>, key: &str, world: &World, depth: u8) -> Result<Value> {
    ensure!(depth < 16, "TypeIO nesting exceeds local limit");
    let tag = fields.field::<u8>(&format!("{key}/tag"))?;
    let mut row = json!({"tag":tag});
    let value = format!("{key}/value");
    match tag {
        0 => {}
        1 => row["value"] = fields.field::<i32>(&value)?.into(),
        2 => row["value"] = fields.field::<i64>(&value)?.into(),
        3 => row["value"] = fields.field::<f32>(&value)?.into(),
        4 => row["value"] = json!(fields.field::<Text>(&value)?),
        5 | 9 => {
            let kind = fields.field::<u8>(&format!("{key}/content_type"))?;
            let id = fields.field::<u16>(&format!("{key}/content_id"))?;
            row["content_type"] = kind.into();
            row["content_id"] = id.into();
            row["name"] = json!(world.name(kind, id));
        }
        7 => {
            row["x"] = fields.field::<i32>(&format!("{key}/x"))?.into();
            row["y"] = fields.field::<i32>(&format!("{key}/y"))?.into();
        }
        10 => row["value"] = (fields.field::<u8>(&value)? != 0).into(),
        11 => row["value"] = fields.field::<f64>(&value)?.into(),
        12 => {
            let tile = fields.field::<u32>(&format!("{key}/tile"))?;
            row["tile"] = tile.into();
            row["building_id"] = building_id(tile).into();
            row["building_kind"] = "Building".into();
        }
        13 | 23 => row["value"] = fields.field::<u16>(&value)?.into(),
        // TypeIO still consumes the legacy byte for tag 15 in old saves.
        15 => row["legacy"] = fields.field::<u8>(&format!("{key}/legacy"))?.into(),
        17 => {
            row["unit_id"] = fields.field::<u32>(&format!("{key}/unit_id"))?.into();
            row["unit_kind"] = "Unit".into();
        }
        19 => {
            row["x"] = fields.field::<f32>(&format!("{key}/x"))?.into();
            row["y"] = fields.field::<f32>(&format!("{key}/y"))?.into();
        }
        20 => row["team"] = fields.field::<u8>(&format!("{key}/team"))?.into(),
        6 | 8 | 14 | 16 | 18 | 21 | 22 => {
            let count_key = format!("{key}/count");
            let count = match tag {
                8 => u32::from(fields.field::<u8>(&count_key)?),
                6 | 18 | 21 => u32::from(fields.field::<u16>(&count_key)?),
                _ => fields.field::<u32>(&count_key)?,
            };
            row["count"] = count.into();
            if tag == 14 {
                // Binary logic data is opaque. Keep the bytes available in hex.
                let start = fields.pos();
                fields.take(count as usize)?;
                fields.span(&format!("{key}/bytes"), start);
                row["bytes"] = count.into();
                return Ok(row);
            }
            // Bound the number of expanded JSON fields, independently of
            // the limit on the compressed map or the size of one RPC.
            ensure!(
                count <= u32::from(u16::MAX),
                "TypeIO array exceeds local limit"
            );
            let mut values = vec![];
            for i in 0..count {
                let part = format!("{key}/elements/{i}");
                values.push(match tag {
                    6 | 21 => fields.field::<i32>(&part)?.into(),
                    8 => fields.field::<u32>(&part)?.into(), // Point2.pack
                    16 => (fields.field::<u8>(&part)? != 0).into(),
                    18 => json!({
                        "x":fields.field::<f32>(&format!("{part}/x"))?,
                        "y":fields.field::<f32>(&format!("{part}/y"))?
                    }),
                    22 => object(fields, &part, world, depth + 1)?,
                    _ => unreachable!(),
                });
            }
            row["elements"] = Value::Array(values);
        }
        _ => anyhow::bail!("Unknown TypeIO object tag {tag}"),
    }
    Ok(row)
}

// RPCs append the value directly after the fixed fields. Reuse the offsets
// produced by Packet::unpack so a variable-length channel does not shift it.
pub(super) fn append(packet: &mut Packet, row: &mut Value, key: &str, world: &World) -> Result<()> {
    let end = packet
        .metadata
        .offsets_info
        .values()
        .map(|m| m.offset + m.size)
        .max()
        .unwrap_or_default();
    let mut fields = Fields::new(&packet.content.body);
    fields.take(end)?;
    row[key] = read(&mut fields, key, world)?;
    packet.metadata.offsets_info.extend(fields.offsets);
    Ok(())
}
