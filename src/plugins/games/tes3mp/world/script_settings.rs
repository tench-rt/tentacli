use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // These lists define which scripts and globals are synchronized.
    let mut value = json!({});
    for key in ["scripts", "globals"] {
        let count = format!("{key}_count");
        let n = d.u32(&count)? as usize;
        value[&count] = n.into();
        value[key] = json!(d.array(key, n, |d, _| Ok(json!({"id": d.string("id")?})))?);
    }
    Ok(value)
});
