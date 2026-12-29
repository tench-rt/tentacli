use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Server prompts are for the user. Never answer login or registration
    // dialogs, or send their contents back as gameplay commands.
    let id = d.i32("dialog_id")?;
    let kind = d.i32("dialog_type")?;
    let mut value = json!({
        "dialog_id": id,
        "dialog_type": kind,
        "label": d.text("label")?,
        "data": d.string("data")?
    });
    match kind {
        1 => value["buttons"] = d.text("buttons")?.into(),
        2 | 3 => value["note"] = d.text("note")?.into(),
        _ => {}
    }
    Ok(value)
});
