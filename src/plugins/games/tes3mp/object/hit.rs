use super::super::decode::handler;
use super::types::{Layout, batch, source};

// Only successful hits carry the damage and impact flags.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.subject()?;
    item["attacker"] = source(d, "attacker")?;
    item["success"] = d.flag("success")?.into();
    if item["success"] == true {
        item["damage"] = d.float("damage")?.into();
        item["block"] = d.flag("block")?.into();
        item["knockdown"] = d.flag("knockdown")?.into();
    }
    Ok(item)
}));
