use super::super::decode::handler;

// A single change to the settlement notification list is length-delimited.
handler!(|d| {
    d.i32("settlement_uid")?;
    d.blob("notification_bytes")?;
    Ok(())
});
