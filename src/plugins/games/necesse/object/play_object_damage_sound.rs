use super::super::decode::handler;

// The block ID identifies the sound source even if the damaged object has already
// disappeared.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    Ok(())
});
