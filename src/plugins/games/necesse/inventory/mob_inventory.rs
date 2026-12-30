use super::super::decode::handler;

// One length-delimited inventory belongs to this mob. It has no player partition
// ID.
handler!(|d| {
    d.i32("mob_uid")?;
    d.content("inventory", super::types::inventory)?;
    Ok(())
});
