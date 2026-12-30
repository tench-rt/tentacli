use super::super::decode::handler;

// The activation UID links this armor set to later updates and its stop message.
handler!(|d| {
    d.u8("slot")?;
    d.registry("buff", super::super::catalog::BUFF)?;
    d.i32("ability_uid")?;
    d.blob("ability_bytes")?;
    Ok(())
});
