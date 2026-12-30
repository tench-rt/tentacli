use super::super::decode::handler;

// The quest list belongs to a world mob. Availability and the marker style share a
// flag byte.
handler!(|d| {
    d.i32("mob_uid")?;
    let n = d.u16("quest_count")?;
    d.values("quest_uids", n.into(), |d, k| d.i32(k).map(|_| ()))?;
    d.flag("has_quest")?;
    d.bits("marker_type", 2)?;
    Ok(())
});
