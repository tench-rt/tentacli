use super::super::decode::handler;

// The four low bits report powered outputs on the tile, one bit per wire color.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.bits("outputs", 4)?;
    Ok(())
});
