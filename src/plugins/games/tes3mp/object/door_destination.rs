use super::super::decode::Point;
use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// CrabNet packs single compressed floats as normalized 16-bit values.
// PacketDoorDestination sends only the destination X and Z rotations.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["teleport"] = d.flag("teleport")?.into();
    if item["teleport"] == true {
        item["destination_cell"] = d.cell("destination_cell")?;
        item["destination"] = json!(d.record::<Point, 12>("destination", true)?);
        for angle in ["rotation_x", "rotation_z"] {
            item[angle] = (f32::from(d.u16(angle)?) / 32767.5 - 1.0).into();
        }
    }
    Ok(item)
}));
