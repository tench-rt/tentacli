use super::super::decode::handler;

// A complete list of current users replaces earlier use deltas at this tile.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.blob("users_bytes")?;
    Ok(())
});
