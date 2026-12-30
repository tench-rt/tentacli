use super::super::decode::handler;

// The target is a level mob UID. The buff record contains any active stack timers.
handler!(|d| {
    d.i32("mob_uid")?;
    d.content("effect", super::types::buff)?;
    d.flag("force_update")?;
    Ok(())
});
