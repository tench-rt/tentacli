use super::super::decode::handler;

// The activation UID links this mount to later updates and its stop message.
handler!(|d| {
    d.u8("slot")?;
    d.i32("mount_uid")?;
    d.i32("ability_uid")?;
    d.blob("ability_bytes")?;
    Ok(())
});
