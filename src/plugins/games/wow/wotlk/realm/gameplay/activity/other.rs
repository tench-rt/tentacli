//! Gameplay is visible by default. Dedicated decoders decide visibility for
//! mixed opcodes such as SPELL_GO, MESSAGECHAT and UPDATE_OBJECT themselves.
use super::{Activity, Opcode, Packet, PacketType, Value, event, label, named};
use crate::plugins::games::wow::wotlk::realm::object;

pub(super) fn project(packet: &Packet, opcode: u32) -> Option<Activity> {
    let name = Opcode::world_name(opcode)?;
    let prefix = match packet.metadata.packet_type {
        PacketType::Incoming => "SMSG_",
        PacketType::Outgoing => "CMSG_",
    };
    let kind = name
        .strip_prefix(prefix)
        .or_else(|| name.strip_prefix("MSG_"))?;
    if background(kind) {
        return None;
    }
    let row = serde_json::from_str::<Value>(&packet.content.json).unwrap_or_default();
    let ids = object::source().references(&row);
    let mut parts = Vec::new();
    for (field, name) in [
        ("spell_id", "spell_name"),
        ("item_entry", "item_name"),
        ("quest_id", "quest_name"),
        ("map_id", "map_name"),
        ("zone_id", "zone_name"),
    ] {
        if let Some(value) = named(&row, field, name) {
            parts.push(value);
        }
    }
    for &id in &ids {
        parts.push(label(&row, id));
    }
    // A named opcode may have no body or no field decoder yet. Leave its
    // path empty so the viewer presents the packet without a false highlight.
    let path = crate::plugins::games::event_field(packet, &row);
    Some(event(kind, path, parts.join(" · "), &ids))
}

fn background(kind: &str) -> bool {
    // Movement orders, cache traffic and handshake/configuration messages.
    if [
        "MOVE_",
        "SPLINE_",
        "FORCE_",
        "USERLIST_",
        "THREAT_",
        "AUTH_",
        "VOICE_",
        "WARDEN_",
        "CHAR_",
        "QUERY_",
        "ACCOUNT_",
        "TIME_SYNC_",
        "DEBUG_",
        "LOGIN_",
        "UPDATE_ACCOUNT_",
        "SERVER_BUCK_",
    ]
    .iter()
    .any(|prefix| kind.starts_with(prefix))
        || kind.ends_with("_ACK")
        || kind.ends_with("_OBSOLETE")
        || kind.contains("_QUERY")
    {
        return true;
    }
    matches!(
        kind,
        "NULL_ACTION"
            | "PING"
            | "PONG"
            | "KEEP_ALIVE"
            | "PLAYER_LOGIN"
            | "SESSION_TRANSFORM"
            | "READY_FOR_ACCOUNT_DATA_TIMES"
            | "REQUEST_ACCOUNT_DATA"
            | "CLIENTCACHE_VERSION"
            | "FEATURE_SYSTEM_STATUS"
            | "LOADING_SCREEN_NOTIFY"
            | "MOTD"
            | "EXPECTED_SPAM_RECORDS"
            | "BINDPOINTUPDATE"
            | "CONTACT_LIST"
            | "JOIN_CHANNEL"
            | "CHANNEL_NOTIFY"
            | "SET_ACTIVE_MOVER"
            | "MULTIPLE_MOVES"
            | "SET_COLLISION_HGT"
            | "SET_FORCED_REACTIONS"
            | "GAMEOBJECT_DESPAWN_ANIM"
            | "GAMEOBJECT_CUSTOM_ANIM"
            | "PLAY_SOUND"
            | "PLAY_SPELL_VISUAL"
            | "PLAY_SPELL_IMPACT"
            | "CAMERA_SHAKE"
            | "GAMETIME_UPDATE"
            | "GAMETIME_SET"
            | "SERVERTIME"
            | "UI_TIME"
            | "WEATHER"
            | "UPDATE_WORLD_STATE"
            | "INIT_WORLD_STATES"
            | "INITIALIZE_FACTIONS"
            | "INSTANCE_DIFFICULTY"
            | "SET_RAID_DIFFICULTY"
            | "QUESTGIVER_STATUS_MULTIPLE"
            | "ACTION_BUTTONS"
            | "INITIAL_SPELLS"
            | "SEND_UNLEARN_SPELLS"
            | "LEARNED_DANCE_MOVES"
            | "LOAD_EQUIPMENT_SET"
            | "ALL_ACHIEVEMENT_DATA"
            | "CRITERIA_UPDATE"
            | "TALENT_UPDATE"
            | "ITEM_TIME_UPDATE"
            | "ITEM_ENCHANT_TIME_UPDATE"
            | "AURA_UPDATE"
            | "AURA_UPDATE_ALL"
            | "HEALTH_UPDATE"
            | "POWER_UPDATE"
            | "HIGHEST_THREAT_UPDATE"
            | "DAMAGE_CALC_LOG"
            | "AURACASTLOG"
            | "SPELLENERGIZELOG"
            | "SPELL_CHANCE_PROC_LOG"
            | "SPELL_CHANCE_RESIST_PUSHBACK"
            | "SPELL_UPDATE_CHAIN_TARGETS"
            | "SPELL_COOLDOWN"
            | "CATEGORY_COOLDOWN"
            | "COOLDOWN_EVENT"
            | "CHANNEL_UPDATE"
            | "NOTIFY_DEST_LOC_SPELL_CAST"
            | "NOTIFY_MISSILE_TRAJECTORY_COLLISION"
    )
}
