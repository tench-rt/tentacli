use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // PacketScriptMemberShort::Object is empty in 0.8.1. There is only
    // an ObjectPacket header, without cell, ID or value for each member.
    let origin = d.u8("origin")?;
    let mut value = json!({"origin": origin});
    if matches!(origin, 3 | 4) {
        value["origin_script"] = d.string("origin_script")?.into();
    }
    value["count"] = d.count()?.into();
    Ok(value)
});
