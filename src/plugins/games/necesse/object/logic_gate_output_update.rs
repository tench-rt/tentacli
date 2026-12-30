use super::super::decode::handler;

// The low four bits are outputs in wire color order, one bit per channel.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.bits("outputs", 4)?;
    Ok(())
});
