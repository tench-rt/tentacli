use super::super::decode::handler;

// The registry ID identifies the switch at this map location.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    Ok(())
});
