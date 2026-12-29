use super::super::decode::Point;
use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Previous XYZ is in the old cell. Only a region transition supplies a
    // new region name (e.g. moving between two adjacent wilderness cells).
    let mut value = json!({
        "cell": d.cell("cell")?,
        "previous_position": d.record::<Point, 12>("previous_position", true)?,
        "changing_region": d.flag("changing_region")?
    });
    if value["changing_region"] == true {
        value["region"] = d.string("region")?.into();
    }
    Ok(value)
});
