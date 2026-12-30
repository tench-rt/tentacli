use super::super::decode::handler;

// The position and total distance travelled are nested inside a size-prefixed
// update.
handler!(|d| {
    d.i32("projectile_uid")?;
    d.content("update", super::types::position)?;
    Ok(())
});
