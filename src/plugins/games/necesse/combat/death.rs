use super::super::decode::handler;

// Removal effects can be sent without killing the mob. Check the death flag.
handler!(|d| {
    d.i32("mob_uid")?;
    d.f32("knockback_x")?;
    d.f32("knockback_y")?;
    d.flag("death")?;
    Ok(())
});
