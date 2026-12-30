use super::super::decode::handler;

// Team membership is keyed by account rather than by a connection slot.
handler!(|d| {
    d.i64("auth_redacted")?;
    d.string("name")?;
    d.i16("team_id")?;
    d.string("team_name")?;
    Ok(())
});
