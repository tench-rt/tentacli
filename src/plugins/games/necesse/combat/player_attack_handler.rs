use super::super::decode::handler;

// The active item's attack handler determines the update format.
handler!(|d| {
    d.u8("action")?;
    d.blob("handler_bytes")?;
    Ok(())
});
