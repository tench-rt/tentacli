use super::super::decode::handler;

// The action selects a phase of the fishing event and the layout of its content
// packet.
handler!(|d| {
    d.u8("action")?;
    d.i32("event_uid")?;
    d.blob("fishing_bytes")?;
    Ok(())
});
