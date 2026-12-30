use super::super::decode::handler;

// Inventory option reported for this slot.
handler!(|d| {
    d.u8("slot")?;
    d.flag("hotbar_locked")?;
    Ok(())
});
