use super::super::decode::handler;

// Expression is an ordinal from the emote wheel.
handler!(|d| {
    d.u8("slot")?;
    d.bits("expression", 3)?;
    Ok(())
});
