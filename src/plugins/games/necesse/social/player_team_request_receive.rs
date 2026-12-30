use super::super::decode::handler;

// A join request names the requesting account.
handler!(|d| {
    d.i64("auth_redacted")?;
    d.string("name")?;
    Ok(())
});
