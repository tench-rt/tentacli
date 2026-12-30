use super::super::decode::handler;

// Chat slot 255 is the server. Other messages reference a player slot.
handler!(|d| {
    d.u8("slot")?;
    d.content("message", super::types::message)?;
    Ok(())
});
