use super::super::decode::handler;

// The layer selects which object shares this square with the terrain. Added and
// accumulated damage are separate integers.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("layer")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.i32("block_id")?;
    super::types::damage(d)?;
    Ok(())
});
