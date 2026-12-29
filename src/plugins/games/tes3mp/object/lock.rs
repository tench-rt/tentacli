use super::super::decode::handler;
use super::types::{Layout, batch};

// This is the signed lock level, separate from a door's movement.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["lock_level"] = d.i32("lock_level")?.into();
    Ok(item)
}));
