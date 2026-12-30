use super::super::decode::handler;

// The final bit distinguishes expulsion from leaving voluntarily.
handler!(|d| {
    d.i64("auth_redacted")?;
    d.string("name")?;
    d.i16("team_id")?;
    d.string("team_name")?;
    d.flag("kicked")?;
    Ok(())
});
