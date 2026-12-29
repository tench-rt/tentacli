use super::super::decode::equipment_item;
use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // Actor equipment is always a snapshot of all 19 InventoryStore slots.
    let items = d.array("equipment", 19, |d, slot| {
        let mut entry = equipment_item(d, false)?;
        entry["slot"] = slot.into();
        Ok(entry)
    })?;
    Ok(json!({"equipment": items}))
}));
