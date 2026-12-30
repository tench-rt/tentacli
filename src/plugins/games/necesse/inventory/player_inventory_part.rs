use super::super::decode::handler;

// The ID indexes the partition order set by
// PlayerInventoryManager.refreshInventoryIDs.
handler!(|d| {
    d.u8("slot")?;
    d.u16("inventory_id")?;
    d.content("inventory", super::types::inventory)?;
    Ok(())
});
