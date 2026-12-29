use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // These are changes to the set of locally loaded cells (0 load, 1
    // unload), distinct from the cell the player is currently standing in.
    let count = d.count()?;
    let cells = d.array("cells", count, |d, _| {
        Ok(json!({
            "action": d.i32("action")?,
            "cell": d.cell("cell")?
        }))
    })?;
    Ok(json!({"count": count, "cells": cells}))
});
