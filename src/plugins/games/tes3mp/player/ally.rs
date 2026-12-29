use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // BitStream::WriteCompressed(RakNetGUID) delegates to ordinary Write.
    let count = d.count()?;
    let allies = d.array("allies", count, |d, _| Ok(json!({"guid": d.u64("guid")?})))?;
    Ok(json!({"count": count, "allies": allies}))
});
