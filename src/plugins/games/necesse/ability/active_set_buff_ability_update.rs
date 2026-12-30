use super::super::decode::handler;

// Updates refer to the current armor set activation by UID. The body is specific
// to the ability.
handler!(|d| {
    d.u8("slot")?;
    d.i32("ability_uid")?;
    d.blob("update_bytes")?;
    Ok(())
});
