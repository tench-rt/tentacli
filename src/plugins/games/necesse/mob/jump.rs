use super::super::decode::handler;

// PacketMobJump reports takeoff position and velocity in the same units as
// MobMovement.
handler!(|d| {
    d.i32("mob_uid")?;
    d.record::<super::types::Position>("position")?;
    Ok(())
});
