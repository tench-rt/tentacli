use super::super::decode::handler;

// ModNetworkData carries the required registry order. Modded IDs cannot be used with the vanilla registry.
handler!(|d| {
    let count = d.u16("count")?;
    d.list("mods", count.into(), |d, _| {
        d.bits("source", 2)?;
        d.string("id")?;
        d.string("version")?;
        d.string("name")?;
        d.flag("client_side")?;
        d.i64("workshop_id")?;
        Ok(())
    })?;
    Ok(())
});
