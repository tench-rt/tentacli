use super::super::decode::handler;
use super::types::{Layout, batch};

// The sound is attached to the indicated player or world reference.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.subject()?;
    item["sound"] = d.string("sound")?.into();
    item["volume"] = d.float("volume")?.into();
    item["pitch"] = d.float("pitch")?.into();
    Ok(item)
}));
