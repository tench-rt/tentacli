use super::super::decode::handler;
use super::types::inventory_item;
use serde_json::json;

handler!(|d| {
    // Inventory actions are snapshot (0), add (1) and remove (2).
    let action = d.i32("action")?;
    let n = d.count()?;
    let items = d.array("items", n, |d, _| inventory_item(d))?;
    Ok(json!({"action": action, "count": n, "items": items}))
});
