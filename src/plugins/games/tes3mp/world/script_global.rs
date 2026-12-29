use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Unlike local variables, globals are looked up by script ID.
    let count = d.count()?;
    let globals = d.array("globals", count, |d, _| {
        let id = d.string("id")?;
        let mut variable = d.variable()?;
        variable["id"] = id.into();
        Ok(variable)
    })?;
    Ok(json!({"count": count, "globals": globals}))
});
