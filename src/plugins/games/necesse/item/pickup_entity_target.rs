use super::super::decode::handler;

// The target can be cleared while the pickup still has a position and velocity.
handler!(|d| {
    d.i32("pickup_uid")?;
    d.content("target", |d| {
        super::types::target(d)?;
        d.record::<super::super::mob::types::Position>("position")?;
        Ok(())
    })?;
    Ok(())
});
