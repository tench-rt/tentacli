use super::super::decode::handler;

// This form addresses the player by slot. MobBuff uses a signed 32-bit UID.
handler!(|d| {
    d.u8("slot")?;
    d.content("effect", super::types::buff)?;
    Ok(())
});
