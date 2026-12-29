use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The action selects exactly one changed field for every faction in
    // this batch. Expulsion is a single bit, unlike rank and reputation.
    let action = d.i32("action")?;
    let count = d.count()?;
    let factions = d.array("factions", count, |d, _| {
        let mut entry = json!({"id": d.string("id")?});
        match action {
            0 => entry["rank"] = d.i32("rank")?.into(),
            1 => entry["expelled"] = d.flag("expelled")?.into(),
            2 => entry["reputation"] = d.i32("reputation")?.into(),
            _ => anyhow::bail!("Unknown TES3MP faction action"),
        }
        Ok(entry)
    })?;
    Ok(json!({"action": action, "count": count, "factions": factions}))
});
