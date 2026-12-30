use super::super::decode::handler;

// The effect payload depends on the pickup registered for this world UID.
handler!(|d| {
    d.i32("pickup_uid")?;
    d.u8("target_slot")?;
    d.blob("effect_bytes")?;
    Ok(())
});
