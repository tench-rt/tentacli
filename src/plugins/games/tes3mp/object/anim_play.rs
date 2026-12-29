use super::super::decode::handler;
use super::types::{Layout, batch};

// Unlike actor animation this omits loop count and persistence.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    item["animation"] = d.text("animation")?.into();
    item["mode"] = d.i32("mode")?.into();
    Ok(item)
}));
