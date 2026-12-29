use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The group names an animation in the actor's model. Count is the loop count.
    Ok(json!({
        "animation": d.text("animation")?,
        "mode": d.i32("mode")?,
        "count": d.i32("count")?,
        "persist": d.flag("persist")?
    }))
});
