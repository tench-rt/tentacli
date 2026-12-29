use super::super::decode::handler;
use super::types::header;
use serde_json::json;

handler!(|d| {
    // SET (0) replaces this cell's list. ADD/REMOVE (1/2) are deltas.
    // REQUEST (3) asks a peer for the current list and changes no state.
    let (cell, count) = header(d)?;
    let action = d.u8("action")?;
    let actors = d.array("actors", count, |d, _| {
        Ok(json!({
            "ref_id": d.text("ref_id")?,
            "ref_num": d.u32("ref_num")?,
            "mp_num": d.u32("mp_num")?
        }))
    })?;
    Ok(json!({
        "cell": cell,
        "count": count,
        "action": action,
        "actors": actors
    }))
});
