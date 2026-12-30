use super::super::decode::handler;

// PacketLevelData dimensions count tiles. Zero is unbounded on 1.4 surface worlds.
handler!(|d| {
    d.registry("level_type", super::super::catalog::LEVEL)?;
    d.group("level", super::types::identifier)?;
    let width = d.i32("width")?;
    let height = d.i32("height")?;
    anyhow::ensure!(width >= 0 && height >= 0, "Invalid Necesse map dimensions");
    let n = d.u16("death_count")?;
    d.list("deaths", n.into(), |d, _| {
        d.i32("seconds_since")?;
        d.i32("x")?;
        d.i32("y")?;
        Ok(())
    })?;
    d.content("settings", |d| {
        let base = d.i32("base_biome_id")?;
        if let Some(b) = super::super::catalog::BIOME.get(base as usize) {
            d.set("base_biome", *b);
        }
        d.flag("cave")?;
        d.flag("protected")?;
        d.flag("raining")?;
        // Level.writeLevelDataPacket appends the world-specific GND map
        // after the weather layer. A content packet bounds unknown types.
        if d.left() > 0 {
            d.extension(super::super::gnd::map);
        }
        Ok(())
    })?;
    super::types::regions(d, [width, height])?;
    Ok(())
});
