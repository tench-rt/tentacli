use super::super::decode::handler;

// The level layer owns the remaining bytes, independently of region layers.
handler!(|d| {
    d.i32("level_hash")?;
    d.u16("layer_id")?;
    Ok(())
});
