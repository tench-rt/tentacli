use super::super::decode::handler;

// A server acknowledgement includes remaining spawn protection in milliseconds.
handler!(|d| {
    d.u8("slot")?;
    d.group("level", super::super::level::types::identifier)?;
    if d.flag("has_protection")? {
        d.i32("protection_ms")?;
    }
    Ok(())
});
