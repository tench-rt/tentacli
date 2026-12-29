use super::super::decode::Stat;
use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Each attribute also carries its skill increase counter. In a snapshot
    // these counters follow the array, in a delta each follows its StatState.
    let full = d.flag("full")?;
    if full {
        return Ok(json!({
            "full": true,
            "attributes": d.record::<[Stat; 8], 160>("attributes", false)?,
            "skill_increases": d.record::<[i32; 8], 32>("skill_increases", false)?
        }));
    }
    let count = d.count()?;
    let values = d.array("attributes", count, |d, _| {
        let index = d.u8("index")?;
        anyhow::ensure!(index < 8, "Invalid TES3MP attribute index");
        Ok(json!({
            "index": index,
            "stat": d.record::<Stat, 20>("stat", false)?,
            "skill_increase": d.i32("skill_increase")?
        }))
    })?;
    Ok(json!({"full": false, "count": count, "attributes": values}))
});
