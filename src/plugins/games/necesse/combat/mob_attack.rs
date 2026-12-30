use super::super::decode::handler;

// Aiming coordinates are world pixels.
handler!(|d| {
    d.i32("mob_uid")?;
    d.i32("aim_x")?;
    d.i32("aim_y")?;
    d.flag("show_all_directions")?;
    Ok(())
});
