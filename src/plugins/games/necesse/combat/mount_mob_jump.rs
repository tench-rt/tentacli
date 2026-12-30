use super::super::decode::handler;

// The UID belongs to the mount. Position includes its horizontal and vertical map
// velocity at takeoff.
handler!(|d| {
    d.i32("mob_uid")?;
    d.record::<super::super::mob::types::Position>("position")?;
    Ok(())
});
