use super::super::decode::handler;

// The custom inventory title is attached to the entity at this tile, such as a
// chest.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.string("name")?;
    Ok(())
});
