use super::super::decode::handler;

// PacketServerStatus includes world settings only for a matching version.
handler!(|d| {
    d.i32("state")?;
    d.i64("world_id")?;
    d.u8("players_online")?;
    d.u8("slots")?;
    d.flag("password_protected")?;
    d.i32("mods_hash")?;
    if d.string("version")? == "1.4.1" {
        d.group("settings", super::types::settings)?;
    }
    Ok(())
});
