use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // Four packed permission bits precede the log level and the server's
    // physics tick rate in Hz. TES3MP 0.8.1 adds the VR settings map.
    let mut value = json!({
        "difficulty": d.i32("difficulty")?,
        "console": d.flag("console")?,
        "bed_rest": d.flag("bed_rest")?,
        "wilderness_rest": d.flag("wilderness_rest")?,
        "wait": d.flag("wait")?,
        "log_level": d.i32("log_level")?,
        "physics_fps": d.float("physics_fps")?
    });
    for name in ["game", "vr"] {
        let count = format!("{name}_count");
        let n = d.u32(&count)? as usize;
        value[&count] = n.into();
        value[name] = json!(d.array(name, n, |d, _| Ok(
            json!({"name": d.text("name")?, "value": d.text("value")?})
        ))?);
    }
    Ok(value)
});
