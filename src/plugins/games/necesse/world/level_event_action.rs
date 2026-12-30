use super::super::decode::handler;

// Actions address a running level event and have event-specific payloads.
handler!(|d| {
    d.i32("event_uid")?;
    d.i16("action_id")?;
    d.blob("action_bytes")?;
    Ok(())
});
