use super::super::decode::handler;

// Object-entity inventories are addressed by tile coordinates on the current map.
handler!(|d| {
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.u16("inventory_slot")?;
    d.content("stack", super::types::stack)?;
    Ok(())
});
