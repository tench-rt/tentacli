use super::super::decode::handler;

// A failed phase still includes the attempted destination in pixels.
handler!(|d| {
    d.i32("mob_uid")?;
    d.f32("x")?;
    d.f32("y")?;
    d.flag("success")?;
    Ok(())
});
