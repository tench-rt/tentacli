use super::super::decode::handler;

// Terrain and object layers share tile coordinates. This updates only the terrain
// and placement flag.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("tile", super::super::catalog::TILE)?;
    d.flag("player_placed")?;
    Ok(())
});
