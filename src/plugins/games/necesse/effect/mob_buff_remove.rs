use super::super::decode::handler;

// The pair of mob UID and buff registry ID identifies the effect being cleared.
handler!(|d| {
    d.i32("mob_uid")?;
    d.registry("buff", super::super::catalog::BUFF)?;
    Ok(())
});
