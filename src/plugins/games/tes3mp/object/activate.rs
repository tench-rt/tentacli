use super::super::decode::handler;
use super::types::{Layout, batch, source};

// Either side may be a player. The first reference is the activated target.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.subject()?;
    item["activator"] = source(d, "activator")?;
    Ok(item)
}));
