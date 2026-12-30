use super::super::decode::handler;

// An invitation refers to a team, not an in-world entity.
handler!(|d| {
    d.i32("team_id")?;
    d.string("team_name")?;
    Ok(())
});
