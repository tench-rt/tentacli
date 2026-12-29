use super::super::decode::handler;
use super::types::{Layout, batch};
use serde_json::json;

// A local variable uses the compiled script's index instead of a name.
handler!(|d| batch(d, Layout::Cell, |d| {
    let mut item = d.reference()?;
    let n = d.u32("variable_count")? as usize;
    item["variable_count"] = n.into();
    item["variables"] = json!(d.array("variables", n, |d, _| {
        let index = d.i32("index")?;
        let mut variable = d.variable()?;
        variable["index"] = index.into();
        Ok(variable)
    })?);
    Ok(item)
}));
