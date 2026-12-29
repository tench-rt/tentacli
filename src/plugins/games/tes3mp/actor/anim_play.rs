use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // The group selects a model animation, count is the loop count.
    Ok(json!({
        "animation": d.text("animation")?,
        "mode": d.i32("mode")?,
        "count": d.i32("count")?,
        "persist": d.flag("persist")?
    }))
}));
