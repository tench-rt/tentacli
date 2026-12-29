use super::super::decode::handler;
use super::types::{Layout, batch};

// An absolute scale factor relative to the original model.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["scale"] = d.float("scale")?.into();
    Ok(item)
}));
