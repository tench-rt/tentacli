use super::super::decode::handler;
use super::types::{Layout, batch};

// The state bit enables or disables an existing world reference.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["enabled"] = d.flag("enabled")?.into();
    Ok(item)
}));
