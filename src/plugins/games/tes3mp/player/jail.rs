use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // These bits suppress the normal teleport and skill changes during jail.
    Ok(json!({
        "days": d.i32("days")?,
        "ignore_teleport": d.flag("ignore_teleport")?,
        "ignore_skills": d.flag("ignore_skills")?,
        "progress_text": d.string("progress_text")?,
        "end_text": d.string("end_text")?
    }))
});
