use super::super::decode::handler;

// The object registry entry selects the entity-specific decoder for this
// length-delimited state.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.blob("state_bytes")?;
    Ok(())
});
