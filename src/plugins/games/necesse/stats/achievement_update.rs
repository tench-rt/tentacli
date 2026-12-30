use super::super::decode::handler;

// The registry entry defines the achievement payload for the player in this slot.
handler!(|d| {
    d.u8("slot")?;
    d.flag("completed")?;
    d.u16("achievement_id")?;
    d.blob("achievement_bytes")?;
    Ok(())
});
