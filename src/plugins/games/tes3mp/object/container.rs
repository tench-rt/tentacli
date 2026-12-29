use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// ContainerItem::actionCount is the amount affected by the transaction,
// distinct from the number of items in the stack.
handler!(|d| batch(d, Layout::Container, |d| {
    let mut item = d.reference()?;
    let n = d.u32("item_count")? as usize;
    anyhow::ensure!(n <= 3000, "Invalid TES3MP container size");
    item["item_count"] = n.into();
    item["items"] = json!(d.array("items", n, |d, _| Ok(json!({
        "ref_id": d.string("ref_id")?,
        "count": d.i32("count")?,
        "charge": d.i32("charge")?,
        "enchantment_charge": d.double("enchantment_charge")?,
        "soul": d.string("soul")?,
        "action_count": d.i32("action_count")?
    })))?);
    Ok(item)
}));
