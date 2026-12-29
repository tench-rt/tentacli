use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // World map grid coordinates are signed. Keep the tile image in HEX
    // without expanding its binary data into thousands of JSON fields.
    let count = d.count()?;
    let tiles = d.array("tiles", count, |d, _| {
        let x = d.i32("x")?;
        let y = d.i32("y")?;
        let n = d.u32("size")? as usize;
        anyhow::ensure!(n <= 1800, "TES3MP map tile exceeds maxImageDataSize");
        Ok(json!({
            "x": x,
            "y": y,
            "size": n,
            "image_bytes": d.bytes("image_bytes", n)?
        }))
    })?;
    Ok(json!({"count": count, "tiles": tiles}))
});
