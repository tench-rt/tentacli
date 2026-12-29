use super::super::decode::handler;
use super::types::{Layout, batch};

// Only the TOPIC choice (0) has an explicit topic ID.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["choice"] = d.u8("choice")?.into();
    if item["choice"] == 0 {
        item["topic"] = d.string("topic")?.into();
    }
    item["gui_id"] = d.i32("gui_id")?.into();
    Ok(item)
}));
