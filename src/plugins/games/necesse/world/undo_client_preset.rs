use super::super::decode::handler;

// The optional bounds identify the tile rectangle affected by undo.
handler!(|d| {
    d.i32("undo_id")?;
    if d.flag("has_bounds")? {
        d.i32("level_hash")?;
        d.i32("tile_x")?;
        d.i32("tile_y")?;
        d.u16("width")?;
        d.u16("height")?;
    }
    Ok(())
});
