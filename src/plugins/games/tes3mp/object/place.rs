use super::super::decode::Position;
use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// Placed objects carry a double enchantment charge. Player inventory
// uses a single. The raw transform includes XYZ Euler angles in radians.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["count"] = d.i32("count")?.into();
    item["charge"] = d.i32("charge")?.into();
    item["enchantment_charge"] = d.double("enchantment_charge")?.into();
    item["soul"] = d.string("soul")?.into();
    item["gold_value"] = d.i32("gold_value")?.into();
    item["position"] = json!(d.record::<Position, 24>("position", false)?);
    item["dropped"] = d.flag("dropped")?.into();
    item["has_container"] = d.flag("has_container")?.into();
    Ok(item)
}));
