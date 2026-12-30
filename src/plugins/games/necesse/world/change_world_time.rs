use super::super::decode::handler;

// Time changes update the world clock independently of the elapsed game time.
handler!(|d| {
    d.i64("world_time_ms")?;
    d.flag("sleeping")?;
    Ok(())
});
