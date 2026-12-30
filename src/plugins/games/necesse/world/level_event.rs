use super::super::decode::handler;

// PacketLevelEvent distinguishes the registered event type from the running instance.
handler!(|d| {
    d.i32("level_hash")?;
    d.registry("event", super::super::catalog::LEVEL_EVENT)?;
    d.content("event_data", |d| {
        d.i32("event_uid")?;
        Ok(())
    })?;
    Ok(())
});
