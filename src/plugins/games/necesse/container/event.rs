use super::super::decode::handler;

// The registered event type determines the layout of the nested content packet.
handler!(|d| {
    d.i16("event_id")?;
    d.blob("event_bytes")?;
    Ok(())
});
