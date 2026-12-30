use super::super::decode::handler;

// The progress payload belongs to the machine or other object entity at this tile.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.blob("progress_bytes")?;
    Ok(())
});
