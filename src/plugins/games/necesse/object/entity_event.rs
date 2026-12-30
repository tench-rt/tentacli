use super::super::decode::handler;

// Object entity events are numbered separately by each block type.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.i16("event_id")?;
    d.blob("event_bytes")?;
    Ok(())
});
