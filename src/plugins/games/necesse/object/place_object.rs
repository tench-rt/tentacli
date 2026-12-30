use super::super::decode::handler;

// The rotation is an object-specific orientation index. Decorations can share the
// same coordinates on different layers.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("slot")?;
    d.i8("layer")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.i8("rotation")?;
    d.flag("by_player")?;
    d.flag("play_sound")?;
    Ok(())
});
