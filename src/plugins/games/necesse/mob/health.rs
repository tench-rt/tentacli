use super::super::decode::handler;

handler!(|d| {
    let id = d.i32("mob_uid")?;
    if d.flag("full")? {
        d.i32("max_health")?;
    }
    d.i32("health")?;
    // Player mob IDs use the low slot range. Only players append isDead.
    if (0..250).contains(&id) {
        d.flag("dead")?;
    }
    Ok(())
});
