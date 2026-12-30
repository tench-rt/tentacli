use super::super::decode::handler;

// The new biome applies to a single tile of the level addressed by its Java hash.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("biome", super::super::catalog::BIOME)?;
    Ok(())
});
