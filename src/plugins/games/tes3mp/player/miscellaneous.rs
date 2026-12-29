use super::super::decode::Point;
use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Mark stores the return cell, XYZ and only the X/Z rotations in radians.
    // This is a recall destination, not the current transform.
    let kind = d.u32("change_type")?;
    match kind {
        0 => Ok(json!({
            "change_type": kind,
            "mark_cell": d.cell("mark_cell")?,
            "mark_position": d.record::<Point, 12>("mark_position", false)?,
            "rotation_x": d.float("rotation_x")?,
            "rotation_z": d.float("rotation_z")?
        })),
        1 => Ok(json!({
            "change_type": kind,
            "selected_spell": d.string("selected_spell")?
        })),
        _ => anyhow::bail!("Unknown TES3MP miscellaneous change"),
    }
});
