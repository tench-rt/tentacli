use super::super::decode::handler;

// The object registry's zero entry clears just this layer.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("layer")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.u8("rotation")?;
    d.flag("player_placed")?;
    Ok(())
});
