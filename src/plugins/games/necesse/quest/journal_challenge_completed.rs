use super::super::decode::handler;

// A completed challenge can still have an unclaimed reward.
handler!(|d| {
    d.i32("entry_id")?;
    d.i32("challenge_id")?;
    d.flag("reward_available")?;
    Ok(())
});
