use super::super::decode::handler;

// The server session echo is zeroed before recording. Slot numbers start at zero.
handler!(|d| {
    d.u64("session_redacted")?;
    d.u8("slot")?;
    d.u8("slots")?;
    d.i64("world_id")?;
    let select = d.flag("character_select")?;
    let fresh = d.flag("needs_appearance")?;
    // PacketConnectApproved carries an existing server character only if
    // outside characters are permitted and the server already knows this ID.
    if select && !fresh {
        d.i32("character_id")?;
        d.group("look", super::super::player::types::look)?;
        d.blob("equipment_bytes")?;
        d.i64("play_time_seconds")?;
        d.string("name")?;
    }
    d.u8("permission")?;
    d.flag("new_journal_entry")?;
    d.flag("strict_authority")?;
    d.content("seasons", |d| {
        for key in [
            "valentines",
            "april_fools",
            "halloween",
            "christmas",
            "new_year",
        ] {
            d.flag(key)?;
        }
        Ok(())
    })?;
    d.content("settings", super::types::settings)?;
    Ok(())
});
