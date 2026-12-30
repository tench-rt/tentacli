use super::super::decode::handler;

// A block class defines its own field order. The content packet is bounded
// independently of the level coordinates.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.blob("fields_bytes")?;
    Ok(())
});
