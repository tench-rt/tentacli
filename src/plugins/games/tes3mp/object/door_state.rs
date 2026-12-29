use super::super::decode::handler;
use super::types::{Layout, batch};

// Door motion uses a signed state code, not the teleport bit.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["door_state"] = d.i32("door_state")?.into();
    Ok(item)
}));
