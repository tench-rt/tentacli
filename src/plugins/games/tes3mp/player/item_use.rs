use super::super::decode::handler;
use super::types::inventory_item;

handler!(|d| {
    // The soul is part of the item instance. A final flag selects enchantment use.
    let mut item = inventory_item(d)?;
    item["using_magic"] = d.flag("using_magic")?.into();
    item["draw_state"] = d.u8("draw_state")?.into();
    Ok(item)
});
