use super::super::decode::handler;
use serde_json::json;

handler!(|d| {
    // The GUID identifies a connection, even if the player changes their name.
    // PacketPlayerBaseInfo compresses each string separately, including empty ones.
    Ok(json!({
        "name": d.string("name")?,
        "model": d.string("model")?,
        "race": d.string("race")?,
        "hair": d.string("hair")?,
        "head": d.string("head")?,
        // ESM::NPC::mFlags is a single byte even though the enum is an int.
        "npc_flags": d.u8("npc_flags")?,
        "birthsign": d.string("birthsign")?,
        "reset_stats": d.flag("reset_stats")?
    }))
});
