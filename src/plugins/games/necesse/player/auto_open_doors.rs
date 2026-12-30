use super::super::decode::handler;

// Movement option reported for this slot.
handler!(|d| {
    d.u8("slot")?;
    d.flag("auto_open_doors")?;
    Ok(())
});
