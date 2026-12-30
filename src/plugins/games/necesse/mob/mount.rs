use super::super::decode::handler;

// A mount UID of -1 dismounts the rider.
handler!(|d| {
    d.i32("mob_uid")?;
    d.i32("mount_uid")?;
    if d.flag("reposition")? {
        d.f32("x")?;
        d.f32("y")?;
    }
    Ok(())
});
