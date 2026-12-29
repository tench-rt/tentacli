use super::{Activity, Opcode, Packet, PacketType, Value, event, object};

pub(super) fn background(op: u8, outgoing: bool) -> bool {
    // Movement acknowledgements, bulk world state, cache traffic, login,
    // patching and account maintenance are not individual game actions.
    matches!(op,
        Opcode::MOVE_REQUEST | Opcode::MOVE_ACK | Opcode::MOVE_PLAYER
        | Opcode::MOBILE_QUERY | Opcode::MOBILE_STATUS | Opcode::MOBILE_STATUS_CHANGE
        | Opcode::WORLD_ITEM | Opcode::WORLD_ITEM_SA | Opcode::PACKET_LIST
        | Opcode::CONTAINER_CONTENTS | Opcode::CONTAINER_ITEM | Opcode::CORPSE_EQUIPMENT
        | Opcode::SINGLE_CLICK | Opcode::MOBILE_NAME | Opcode::PROPERTY_LIST_INFO
        | Opcode::OBJECT_PROPERTIES | Opcode::OBJECT_HELP_REQUEST | Opcode::OBJECT_HELP
        | Opcode::EFFECT | Opcode::HUED_EFFECT | Opcode::PARTICLE_EFFECT
        | Opcode::DRAG_ANIMATION | Opcode::BLOOD | Opcode::BOAT_MOVEMENT
        | Opcode::GLOBAL_LIGHT | Opcode::PERSONAL_LIGHT | Opcode::PLAY_MUSIC
        | Opcode::GAME_TIME | Opcode::SEASON | Opcode::VIEW_RANGE
        | Opcode::TIME_SYNC_REQUEST | Opcode::TIME_SYNC_RESPONSE
        | Opcode::TRIP_TIME | Opcode::USER_TRIP_TIME | Opcode::PING | Opcode::SEQUENCE
        | Opcode::PAUSE | Opcode::UNKNOWN_32 | Opcode::CLIENT_METRICS | Opcode::SYSTEM_INFO
        | Opcode::RESOURCE_VERSIONS..=Opcode::SCRIPT_NAMES | Opcode::RESOURCE_QUERY
        | Opcode::RESOURCE_DATA | Opcode::SEND_RESOURCES | Opcode::UPDATE_REGIONS
        | Opcode::LOAD_AREA | Opcode::LOAD_AREA_REQUEST | Opcode::UPDATE_MULTI_DATA
        | Opcode::ACCOUNT_LOGIN..=Opcode::CHARACTER_LIST_UPDATE | Opcode::ACCOUNT_ID
        | Opcode::ACCOUNT_LOGIN_EXTENDED | Opcode::GAME_LOGIN | Opcode::LOGIN_SEED
        | Opcode::LOGIN_COMPLETE | Opcode::LOGIN_DELAY | Opcode::SUPPORTED_FEATURES
        | Opcode::PLAY_CHARACTER | Opcode::CREATE_CHARACTER | Opcode::CREATE_CHARACTER_OLD
        | Opcode::CREATE_CHARACTER_EC | Opcode::CHARACTER_TRANSFER
        | Opcode::SELECT_SERVER | Opcode::SERVER_LIST | Opcode::SERVER_RELAY
        | Opcode::SERVER_LISTING..=Opcode::SERVER_LIST_REMOVE | Opcode::CHARACTER_LIST
        | Opcode::CONFIGURATION_FILE | Opcode::CLIENT_VERSION | Opcode::CLIENT_TYPE
        | Opcode::KR_ENCRYPTION_RESPONSE | Opcode::ASSIST_VERSION | Opcode::RAZOR_HANDSHAKE
        | Opcode::KRRIOS | Opcode::ORION_MESSAGE | Opcode::BUG_REPORT | Opcode::CRASH_REPORT
    ) || (!outgoing && matches!(op, Opcode::EQUIP_ITEM | Opcode::SKILLS))
        || (outgoing
            && matches!(
                op,
                Opcode::MOBILE_ATTRIBUTES
                    | Opcode::HEALTH_BAR
                    | Opcode::HEALTH_BAR_UPDATE
                    | Opcode::UPDATE_HITS
                    | Opcode::UPDATE_MANA
                    | Opcode::UPDATE_STAMINA
            ))
}

pub(super) fn project(packet: &Packet, op: u8, row: &Value) -> Option<Activity> {
    let kind = match (op, packet.metadata.packet_type) {
        (Opcode::ATTACK_ENDED, _) if packet.metadata.packet_name == "PET_WINDOW" => "PET_WINDOW",
        (Opcode::EXTENDED_COMMAND, _) => {
            // 0xBF multiplexes actions, client capabilities and cache updates.
            match row["command"].as_u64()? {
                0x00..=0x02
                | 0x05
                | 0x08
                | 0x0B
                | 0x0F..=0x12
                | 0x18
                | 0x19
                | 0x1D
                | 0x20
                | 0x24
                | 0x26
                | 0x2B
                | 0x33
                | 0xBEEF => return None,
                0x06 => "PARTY",
                0x25 if row["ability_changed"] != true => return None,
                0x25 if row["active"] == true => "ABILITY_ON",
                0x25 => "ABILITY_OFF",
                _ => "COMMAND",
            }
        }
        (Opcode::TEXT_COMMAND | Opcode::ENCODED_COMMAND, _) => "COMMAND",
        (Opcode::BUFF, _) if row["count"] == 0 => "BUFF_REMOVED",
        (Opcode::BUFF, _) => "BUFF",
        (Opcode::SKILLS, PacketType::Outgoing) => "SKILL_LOCK",
        (Opcode::TARGET, PacketType::Outgoing) => "TARGET_RESPONSE",
        (Opcode::LOGOUT_ACK, PacketType::Outgoing) => "LOGOUT_REQUEST",
        (Opcode::ASCII_PROMPT, PacketType::Outgoing) => "ASCII_PROMPT_RESPONSE",
        (Opcode::UNICODE_PROMPT, PacketType::Outgoing) => "UNICODE_PROMPT_RESPONSE",
        _ => Opcode::get_opcode_name(op)?,
    };
    let mut parts = Vec::new();
    if let Some(name) = row["command_name"].as_str().filter(|_| kind == "COMMAND") {
        parts.push(name.to_owned());
    }
    for key in [
        "spell_name",
        "skill_name",
        "icon_name",
        "action_name",
        "layer_name",
    ] {
        if let Some(name) = row[key].as_str().filter(|s| !s.is_empty()) {
            parts.push(name.to_owned());
        }
    }
    let path = crate::plugins::games::event_field(packet, row);
    let mut action = event(kind, path, String::new(), &[]);
    // Only named public fields are safe to summarize. Never copy raw request
    // arguments, credentials, chat channel commands or prompt replies.
    for field in [
        "serial",
        "item",
        "target",
        "mobile",
        "container",
        "vendor",
        "owner",
    ] {
        if let Some(obj) = object(row, field)
            && !action.objects.contains(&u64::from(obj.id))
        {
            parts.push(obj.label);
            action.participant(obj.id.into(), Some(obj.kind));
        }
    }
    if let Some(count) = row["amount"].as_u64() {
        parts.push(format!("×{count}"));
    }
    action.text = parts.join(" · ");
    Some(action)
}
