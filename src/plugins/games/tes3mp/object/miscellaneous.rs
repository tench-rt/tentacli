use super::super::decode::handler;
use super::types::{Layout, batch};

// Merchant gold pool with the last in-game restock hour and day.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["gold_pool"] = d.u32("gold_pool")?.into();
    item["restock_hour"] = d.float("restock_hour")?.into();
    item["restock_day"] = d.i32("restock_day")?.into();
    Ok(item)
}));
