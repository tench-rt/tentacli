use super::super::decode::Position;
use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// A triggered trap carries a pose, a disarmed trap only the flag.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["disarmed"] = d.flag("disarmed")?.into();
    if item["disarmed"] == false {
        item["position"] = json!(d.record::<Position, 24>("position", false)?);
    }
    Ok(item)
}));
