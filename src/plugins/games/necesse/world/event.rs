use super::super::decode::handler;

// World events use their own registry, independent of events scoped to a level.
handler!(|d| {
    d.registry("event", super::super::catalog::WORLD_EVENT)?;
    d.blob("event_bytes")?;
    Ok(())
});
