use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// HLTV_ACTIVE has no payload. HLTV_STATUS carries the proxy, spectator
// and slot counts, as in Proxy::ParseStatusMsg.
command_handler!(|d, _s| {
    let mode = d.number("mode", 8)?;
    let mut value = json!({"mode":mode});
    match mode {
        0 => value["opcode_meaning"] = json!("HLTV active"),
        1 => {
            value["proxies"] = json!(d.number("proxies", 16)?);
            value["slots"] = json!(d.number("slots", 32)?);
            value["spectators"] = json!(d.number("spectators", 32)?);
        }
        _ => anyhow::bail!("Unexpected HLTV control mode {mode}"),
    }
    Ok(value)
});
