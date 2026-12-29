use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Only cells in this list are invalidated. An exterior key is its grid.
    let count = d.count()?;
    let cells = d.array("cells", count, |d, _| Ok(json!({"cell": d.cell("cell")?})))?;
    Ok(json!({"count": count, "cells": cells}))
});
