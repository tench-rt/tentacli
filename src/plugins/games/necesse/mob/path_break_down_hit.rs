use super::super::decode::handler;

// The two flags describe which side of an obstructing tile the mob hits.
handler!(|d| {
    d.i32("mob_uid")?;
    d.flag("direction")?;
    d.flag("horizontal")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    Ok(())
});
