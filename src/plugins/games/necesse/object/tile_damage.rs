use super::super::decode::handler;

// TileDamage carries a 32-bit type ID. The added amount belongs to this hit only.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.i32("tile_id")?;
    super::types::damage(d)?;
    Ok(())
});
