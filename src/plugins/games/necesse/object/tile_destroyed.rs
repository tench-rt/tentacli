use super::super::decode::handler;

// The flag selects the registry of the destroyed ID. Only objects append a layer
// index.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    let kind = d.u16("destroyed_id")?;
    if d.flag("is_tile")? {
        if let Some(name) = super::super::catalog::TILE.get(kind as usize) {
            d.set("tile", *name);
        }
    } else {
        d.u8("layer")?;
        if let Some(name) = super::super::catalog::OBJECT.get(kind as usize) {
            d.set("block", *name);
        }
    }
    Ok(())
});
