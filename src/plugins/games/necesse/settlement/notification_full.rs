use super::super::decode::handler;

// These notifications belong to the settlement, even if its owner is on another
// level.
handler!(|d| {
    d.i32("settlement_uid")?;
    d.blob("notifications_bytes")?;
    Ok(())
});
