use super::super::decode::handler;

// The slot identifies the installer. Logic gates have a separate layer from
// ordinary objects.
handler!(|d| {
    d.i32("level_hash")?;
    d.u8("slot")?;
    d.registry("gate", super::super::catalog::LOGIC_GATE)?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    Ok(())
});
