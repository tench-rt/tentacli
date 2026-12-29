use super::super::decode::equipment_item;
use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Player equipment uses a one-bit snapshot flag. Deltas carry signed
    // 32-bit slot indices. An empty ref_id explicitly clears that slot.
    let full = d.flag("full")?;
    let count = if full { 19 } else { d.count()? };
    anyhow::ensure!(count <= 19, "Invalid TES3MP equipment count");
    let slots = d.array("equipment", count, |d, i| {
        let slot = if full { i } else { d.u32("slot")? as usize };
        anyhow::ensure!(slot < 19, "Invalid TES3MP equipment slot");
        let mut entry = equipment_item(d, true)?;
        entry["slot"] = slot.into();
        Ok(entry)
    })?;
    Ok(json!({"full": full, "count": count, "equipment": slots}))
});
