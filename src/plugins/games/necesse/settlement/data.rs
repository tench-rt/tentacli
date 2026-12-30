use super::super::decode::handler;

// Settlement UIDs are stable across packets. The flag distinguishes a snapshot
// from a partial update.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("settlement_uid")?;
    d.flag("full")?;
    d.blob("settlement_bytes")?;
    Ok(())
});
