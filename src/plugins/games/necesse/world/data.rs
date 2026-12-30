use super::super::decode::handler;

// WorldEntity sends elapsed game time and the independent day/night clock in milliseconds.
handler!(|d| {
    d.i64("time_ms")?;
    d.i64("world_time_ms")?;
    d.flag("sleeping")?;
    Ok(())
});
