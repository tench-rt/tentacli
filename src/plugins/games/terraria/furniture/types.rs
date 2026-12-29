use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::fields::Fields;
use crate::plugins::games::terraria::objects::{Key, World};

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct DisplayedItem {
    // TileEntity.ReadExtraData puts the prefix before the stack. The
    // individual hat rack and doll updates use a different order.
    item_type: i16,
    prefix: u8,
    stack: i16,
}

// TEHatRack and TEDisplayDoll serialize occupied slots only. Keep the
// indices stable across snapshots and the individual updates in 121/124.
#[derive(Clone, Copy)]
pub(super) enum Display {
    HatRack,
    Mannequin,
}

impl Display {
    fn slot_count(self) -> usize {
        match self {
            Self::HatRack => 4,
            Self::Mannequin => 19,
        }
    }

    // ReadExtraData walks gear, dyes and misc in that order. On PC 329
    // bits 1 and 2 of the extension hold the mount and its dye. Bit 0
    // is the held item, stored after both nine-slot arrays.
    fn flag(self, slot: usize) -> (&'static str, u8) {
        match self {
            Self::HatRack => ("hat_mask", 1 << slot),
            Self::Mannequin => match slot {
                0..=7 => ("gear_mask", 1 << slot),
                8 => ("extra", 2),
                9..=16 => ("dye_mask", 1 << (slot - 9)),
                17 => ("extra", 4),
                _ => ("extra", 1),
            },
        }
    }

    pub(super) fn card<'a>(
        self,
        world: &'a mut World,
        entity: i32,
        row: &mut Value,
    ) -> &'a mut Value {
        let key = Key::Entity(entity);
        let id = world.id(key);
        let (kind, label) = match self {
            Self::HatRack => (5, "Hat rack"),
            Self::Mannequin => (3, "Mannequin"),
        };
        if world.get(key).is_none() {
            row["name"] = format!("{label} · entity {entity}").into();
            row["change"] = "appeared".into();
        }
        world.reference(key, row);
        world.objects.entry(id).or_insert_with(|| {
            json!({
                "object_id": id, "kind": row["kind"], "name": row["name"],
                "entity_id": entity, "entity_type": kind, "items": vec![Value::Null; self.slot_count()]
            })
        })
    }

    pub(super) fn set_slot(
        self,
        world: &mut World,
        entity: i32,
        row: &mut Value,
        slot: usize,
        item_type: i16,
    ) {
        let card = self.card(world, entity, row);
        let (field, bit) = self.flag(slot);
        let mask = card[field].as_u64().unwrap_or_default() as u8;
        let Some(item) = card["items"].get_mut(slot) else {
            return;
        };
        if item_type == 0 || row["stack"] == 0 {
            if let Some(name) = item.get("item_name") {
                row["previous_item"] = name.clone();
            }
            *item = Value::Null;
            card[field] = (mask & !bit).into();
        } else {
            row["item_name"] = catalog::item(item_type).into();
            *item = json!({
                "item_type": item_type, "item_name": row["item_name"],
                "stack": row["stack"], "prefix": row["prefix"]
            });
            card[field] = (mask | bit).into();
        }
    }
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
    let mut display = None;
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
            display = Some(Display::Mannequin);
            let gear = fields.field::<u8>(&format!("{prefix}gear_mask"))?;
            let dyes = fields.field::<u8>(&format!("{prefix}dye_mask"))?;
            let pose = fields.field::<u8>(&format!("{prefix}pose"))?;
            let extra = fields.field::<u8>(&format!("{prefix}extra"))?;
            row["gear_mask"] = gear.into();
            row["dye_mask"] = dyes.into();
            row["pose"] = pose.into();
            row["extra"] = extra.into();
            Display::Mannequin.slot_count()
        }
        5 => {
            let mask = fields.field::<u8>(&format!("{prefix}hat_mask"))?;
            row["hat_mask"] = mask.into();
            display = Some(Display::HatRack);
            Display::HatRack.slot_count()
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
        if let Some(display) = display {
            let (field, bit) = display.flag(index);
            if row[field].as_u64().unwrap_or_default() & u64::from(bit) == 0 {
                items.push(Value::Null);
                continue;
            }
        }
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
