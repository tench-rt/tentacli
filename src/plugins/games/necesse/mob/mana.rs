use super::super::decode::handler;

// Only a full refresh sets the maximum. Spending time is a world timestamp in
// milliseconds.
handler!(|d| {
    d.i32("mob_uid")?;
    if d.flag("full")? {
        d.i32("max_mana")?;
    }
    d.f32("mana")?;
    d.i64("last_spent_ms")?;
    d.flag("exhausted")?;
    Ok(())
});
