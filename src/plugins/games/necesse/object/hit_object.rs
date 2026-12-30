use super::super::decode::handler;

// The attack describes damage before mitigation. A damage update reports the
// actual loss.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.registry("block", super::super::catalog::OBJECT)?;
    d.content("attack", super::super::combat::types::damage)?;
    Ok(())
});
