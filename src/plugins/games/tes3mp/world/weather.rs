use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The force bit distinguishes an immediate change from a transition.
    // Weather IDs are signed, so that a missing queued weather retains -1.
    Ok(json!({
        "force": d.flag("force")?,
        "region": d.string("region")?,
        "current": d.i32("current")?,
        "next": d.i32("next")?,
        "queued": d.i32("queued")?,
        "transition": d.float("transition")?
    }))
});
