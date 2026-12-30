use super::super::decode::handler;

// Presets carry a compressed placement script. Only inspect the transmitted bytes.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("undo_id")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    let n = d.u32("size")?;
    d.opaque("compressed_preset_bytes", n as usize)?;
    Ok(())
});
