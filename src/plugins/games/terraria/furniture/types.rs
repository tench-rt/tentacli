use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Fields;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct DisplayedItem {
    // TileEntity.ReadExtraData puts the prefix before the stack. The
    // individual hat rack and doll updates use a different order.
    item_type: i16,
    prefix: u8,
    stack: i16,
}

// TileEntitiesManager.RegisterAll fixes these IDs. Message 86 supplies
// the ID before its presence byte. A section embeds it after the type.
pub(crate) fn read_entity(
    fields: &mut Fields<'_>,
    prefix: &str,
    external: Option<i32>,
) -> Result<Value> {
    let kind = fields.field::<u8>(&format!("{prefix}entity_type"))?;
    let id = match external {
        Some(id) => id,
        None => fields.field::<i32>(&format!("{prefix}entity_id"))?,
    };
    let x = fields.field::<i16>(&format!("{prefix}tile_x"))?;
    let y = fields.field::<i16>(&format!("{prefix}tile_y"))?;
    let labels = [
        "Training dummy",
        "Item frame",
        "Logic sensor",
        "Mannequin",
        "Weapons rack",
        "Hat rack",
        "Food platter",
        "Teleportation pylon",
        "Display jar",
        "Kite anchor",
        "Critter anchor",
    ];
    ensure!(
        (kind as usize) < labels.len(),
        "Unknown tile entity type {kind}"
    );
    let mut row = json!({"entity_id":id, "entity_type":kind, "tile_x":x, "tile_y":y,
        "name":format!("{} at ({x}, {y})",labels[kind as usize])});
    let count = match kind {
        0 => {
            row["dummy_npc"] = fields.field::<i16>(&format!("{prefix}dummy_npc"))?.into();
            0
        }
        1 | 4 | 6 | 8 => 1,
        2 if external.is_none() => {
            row["check"] = fields.field::<u8>(&format!("{prefix}check"))?.into();
            row["on"] = fields.field::<u8>(&format!("{prefix}on"))?.into();
            0
        }
        3 => {
            // The extension holds the misc slot and the ninth equipment
            // and dye slots. The three arrays appear in equipment, dye, misc order.
            let gear = fields.field::<u8>(&format!("{prefix}gear_mask"))?;
            let dyes = fields.field::<u8>(&format!("{prefix}dye_mask"))?;
            let pose = fields.field::<u8>(&format!("{prefix}pose"))?;
            let extra = fields.field::<u8>(&format!("{prefix}extra"))?;
            row["gear_mask"] = gear.into();
            row["dye_mask"] = dyes.into();
            row["pose"] = pose.into();
            row["extra"] = extra.into();
            gear.count_ones() + dyes.count_ones() + (extra & 7).count_ones()
        }
        5 => {
            let mask = fields.field::<u8>(&format!("{prefix}hat_mask"))?;
            row["hat_mask"] = mask.into();
            (mask & 15).count_ones()
        }
        9 | 10 => {
            let ty = fields.field::<i16>(&format!("{prefix}item_type"))?;
            row["item_type"] = ty.into();
            row["item_name"] = catalog::item(ty).into();
            0
        }
        _ => 0,
    };
    let mut items = Vec::new();
    for index in 0..count {
        let item: DisplayedItem = fields.record(&format!("{prefix}items/{index}/"))?;
        let mut value = serde_json::to_value(&item)?;
        if item.item_type != 0 {
            value["item_name"] = catalog::item(item.item_type).into();
        }
        items.push(value);
    }
    row["items"] = Value::Array(items);
    Ok(row)
}
