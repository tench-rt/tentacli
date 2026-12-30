use super::super::decode::handler;

// One damage record covers the terrain and base object. Decorations are appended
// only when the flag is set.
handler!(|d| {
    d.i32("level_hash")?;
    d.i32("tile_x")?;
    d.i32("tile_y")?;
    d.content("damage", |d| {
        d.u16("tile_damage")?;
        d.u16("base_damage")?;
        if d.flag("other_layers")? {
            let count = super::super::catalog::OBJECT_LAYER.len() - 1;
            d.values("layer_damage", count, |d, k| d.u16(k).map(|_| ()))?;
        }
        d.i64("last_damage_ms")?;
        d.flag("extended_recovery")?;
        Ok(())
    })?;
    Ok(())
});
