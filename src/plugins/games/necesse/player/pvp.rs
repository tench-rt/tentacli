use super::super::decode::handler;

// Slot 255 controls server-wide forced PvP.
handler!(|d| {
    d.u8("slot")?;
    d.flag("pvp")?;
    Ok(())
});
