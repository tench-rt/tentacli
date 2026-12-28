use super::super::opcodes::opcodes;
use crate::client::PacketType;

opcodes! {
    pub struct Opcode(u8) {
        pub const CREATE_CHARACTER_OLD: u8 = 0x00;
        pub const DISCONNECT: u8 = 0x01;
        pub const MOVE_REQUEST: u8 = 0x02;
        pub const ASCII_SPEECH: u8 = 0x03;
        pub const GOD_MODE_REQUEST: u8 = 0x04;
        pub const ATTACK_REQUEST: u8 = 0x05;
        pub const DOUBLE_CLICK: u8 = 0x06;
        pub const LIFT_ITEM: u8 = 0x07;
        pub const DROP_ITEM: u8 = 0x08;
        pub const SINGLE_CLICK: u8 = 0x09;
        pub const EDIT_OBJECT: u8 = 0x0A;
        pub const DAMAGE: u8 = 0x0B;
        pub const EDIT_TILE_DATA: u8 = 0x0C;
        pub const EDIT_NPC_DATA: u8 = 0x0D;
        pub const EDIT_TEMPLATE_DATA: u8 = 0x0E;
        pub const PAPERDOLL_OLD: u8 = 0x0F;
        pub const EDIT_HUE_DATA: u8 = 0x10;
        pub const MOBILE_STATUS: u8 = 0x11;
        pub const TEXT_COMMAND: u8 = 0x12;
        pub const EQUIP_REQUEST: u8 = 0x13;
        pub const CHANGE_ELEVATION: u8 = 0x14;
        pub const FOLLOW: u8 = 0x15;
        pub const HEALTH_BAR_UPDATE: u8 = 0x16;
        pub const HEALTH_BAR: u8 = 0x17;
        pub const ADD_SCRIPT: u8 = 0x18;
        pub const EDIT_NPC_SPEECH: u8 = 0x19;
        pub const WORLD_ITEM: u8 = 0x1A;
        pub const LOGIN_CONFIRM: u8 = 0x1B;
        pub const ASCII_MESSAGE: u8 = 0x1C;
        pub const REMOVE_OBJECT: u8 = 0x1D;
        pub const CONTROL_ANIMATION: u8 = 0x1E;
        pub const EXPLOSION: u8 = 0x1F;
        pub const MOBILE_UPDATE: u8 = 0x20;
        pub const MOVE_REJECT: u8 = 0x21;
        pub const MOVE_ACK: u8 = 0x22;
        pub const DRAG_ANIMATION: u8 = 0x23;
        pub const OPEN_CONTAINER: u8 = 0x24;
        pub const CONTAINER_ITEM: u8 = 0x25;
        pub const KICK_PLAYER: u8 = 0x26;
        pub const LIFT_REJECT: u8 = 0x27;
        pub const DROP_FAILED: u8 = 0x28;
        pub const DROP_ACCEPTED: u8 = 0x29;
        pub const BLOOD: u8 = 0x2A;
        pub const GOD_MODE: u8 = 0x2B;
        pub const DEATH_STATUS: u8 = 0x2C;
        pub const MOBILE_ATTRIBUTES: u8 = 0x2D;
        pub const EQUIP_ITEM: u8 = 0x2E;
        pub const SWING: u8 = 0x2F;
        pub const ATTACK_ACCEPTED: u8 = 0x30;
        pub const ATTACK_ENDED: u8 = 0x31;
        // ClassicUO registers this ID but leaves its single byte uninterpreted.
        pub const UNKNOWN_32: u8 = 0x32;
        pub const PAUSE: u8 = 0x33;
        pub const MOBILE_QUERY: u8 = 0x34;
        pub const ADD_RESOURCE: u8 = 0x35;
        pub const RESOURCE_TILE_DATA: u8 = 0x36;
        pub const MOVE_OBJECT: u8 = 0x37;
        pub const PATHFIND: u8 = 0x38;
        pub const REMOVE_FROM_GROUP: u8 = 0x39;
        pub const SKILLS: u8 = 0x3A;
        pub const VENDOR_BUY: u8 = 0x3B;
        pub const CONTAINER_CONTENTS: u8 = 0x3C;
        pub const SHIP: u8 = 0x3D;
        pub const RESOURCE_VERSIONS: u8 = 0x3E;
        pub const UPDATE_STATICS: u8 = 0x3F;
        pub const UPDATE_TERRAIN: u8 = 0x40;
        pub const UPDATE_TERRAIN_DATA: u8 = 0x41;
        pub const UPDATE_ART: u8 = 0x42;
        pub const UPDATE_ANIMATION: u8 = 0x43;
        pub const UPDATE_HUES: u8 = 0x44;
        pub const VERSION_OK: u8 = 0x45;
        pub const NEW_ART: u8 = 0x46;
        pub const NEW_TERRAIN: u8 = 0x47;
        pub const NEW_ANIMATION: u8 = 0x48;
        pub const NEW_HUES: u8 = 0x49;
        pub const DELETE_ART: u8 = 0x4A;
        pub const CHECK_VERSION: u8 = 0x4B;
        pub const SCRIPT_NAMES: u8 = 0x4C;
        pub const EDIT_SCRIPT: u8 = 0x4D;
        pub const PERSONAL_LIGHT: u8 = 0x4E;
        pub const GLOBAL_LIGHT: u8 = 0x4F;
        pub const BOARD_HEADER: u8 = 0x50;
        pub const BOARD_MESSAGE: u8 = 0x51;
        pub const BOARD_POST: u8 = 0x52;
        pub const POPUP_MESSAGE: u8 = 0x53;
        pub const PLAY_SOUND: u8 = 0x54;
        pub const LOGIN_COMPLETE: u8 = 0x55;
        pub const MAP_DATA: u8 = 0x56;
        pub const UPDATE_REGIONS: u8 = 0x57;
        pub const NEW_REGION: u8 = 0x58;
        pub const NEW_CONTEXT_EFFECT: u8 = 0x59;
        pub const UPDATE_CONTEXT_EFFECT: u8 = 0x5A;
        pub const GAME_TIME: u8 = 0x5B;
        pub const RESTART_VERSION: u8 = 0x5C;
        pub const PLAY_CHARACTER: u8 = 0x5D;
        pub const SERVER_LISTING: u8 = 0x5E;
        pub const SERVER_LIST_ADD: u8 = 0x5F;
        pub const SERVER_LIST_REMOVE: u8 = 0x60;
        pub const DELETE_STATIC: u8 = 0x61;
        pub const MOVE_STATIC: u8 = 0x62;
        pub const LOAD_AREA: u8 = 0x63;
        pub const LOAD_AREA_REQUEST: u8 = 0x64;
        pub const WEATHER: u8 = 0x65;
        pub const BOOK_DATA: u8 = 0x66;
        pub const SIMPED: u8 = 0x67;
        pub const ATTACH_SCRIPT: u8 = 0x68;
        pub const CHANGE_SPEECH_COLORS: u8 = 0x69;
        pub const NOTIFY_FRIEND: u8 = 0x6A;
        pub const USE_KEY: u8 = 0x6B;
        pub const TARGET: u8 = 0x6C;
        pub const PLAY_MUSIC: u8 = 0x6D;
        pub const ANIMATION: u8 = 0x6E;
        pub const TRADE: u8 = 0x6F;
        pub const EFFECT: u8 = 0x70;
        pub const BULLETIN_BOARD: u8 = 0x71;
        pub const WAR_MODE: u8 = 0x72;
        pub const PING: u8 = 0x73;
        pub const BUY_LIST: u8 = 0x74;
        pub const RENAME_CHARACTER: u8 = 0x75;
        pub const SERVER_CHANGE: u8 = 0x76;
        pub const MOBILE_MOVING: u8 = 0x77;
        pub const MOBILE_INCOMING: u8 = 0x78;
        pub const RESOURCE_QUERY: u8 = 0x79;
        pub const RESOURCE_DATA: u8 = 0x7A;
        pub const SEQUENCE: u8 = 0x7B;
        pub const OPEN_MENU: u8 = 0x7C;
        pub const MENU_RESPONSE: u8 = 0x7D;
        pub const GOD_VIEW_QUERY: u8 = 0x7E;
        pub const GOD_VIEW_DATA: u8 = 0x7F;
        pub const ACCOUNT_LOGIN: u8 = 0x80;
        pub const CHANGE_CHARACTER: u8 = 0x81;
        pub const LOGIN_REJECT: u8 = 0x82;
        pub const DELETE_CHARACTER: u8 = 0x83;
        pub const CHANGE_PASSWORD: u8 = 0x84;
        pub const DELETE_CHARACTER_ERROR: u8 = 0x85;
        pub const CHARACTER_LIST_UPDATE: u8 = 0x86;
        pub const SEND_RESOURCES: u8 = 0x87;
        pub const PAPERDOLL: u8 = 0x88;
        pub const CORPSE_EQUIPMENT: u8 = 0x89;
        pub const TRIGGER_EDIT: u8 = 0x8A;
        pub const SIGN_GUMP: u8 = 0x8B;
        pub const SERVER_RELAY: u8 = 0x8C;
        pub const CREATE_CHARACTER_EC: u8 = 0x8D;
        pub const MOVE_CHARACTER: u8 = 0x8E;
        pub const DISPLAY_MAP: u8 = 0x90;
        pub const GAME_LOGIN: u8 = 0x91;
        pub const UPDATE_MULTI_DATA: u8 = 0x92;
        pub const OPEN_BOOK: u8 = 0x93;
        pub const UPDATE_SKILL_DATA: u8 = 0x94;
        pub const DYE: u8 = 0x95;
        pub const GAME_CENTRAL_MONITOR: u8 = 0x96;
        pub const MOVE_PLAYER: u8 = 0x97;
        pub const MOBILE_NAME: u8 = 0x98;
        pub const MULTI_PLACEMENT: u8 = 0x99;
        pub const ASCII_PROMPT: u8 = 0x9A;
        pub const HELP_REQUEST: u8 = 0x9B;
        pub const REQUEST_ASSISTANCE: u8 = 0x9C;
        pub const GM_SINGLE: u8 = 0x9D;
        pub const SELL_LIST: u8 = 0x9E;
        pub const SELL_REPLY: u8 = 0x9F;
        pub const SELECT_SERVER: u8 = 0xA0;
        pub const UPDATE_HITS: u8 = 0xA1;
        pub const UPDATE_MANA: u8 = 0xA2;
        pub const UPDATE_STAMINA: u8 = 0xA3;
        pub const SYSTEM_INFO: u8 = 0xA4;
        pub const OPEN_URL: u8 = 0xA5;
        pub const TIP: u8 = 0xA6;
        pub const TIP_REQUEST: u8 = 0xA7;
        pub const SERVER_LIST: u8 = 0xA8;
        pub const CHARACTER_LIST: u8 = 0xA9;
        pub const ATTACK_TARGET: u8 = 0xAA;
        pub const TEXT_ENTRY: u8 = 0xAB;
        pub const TEXT_ENTRY_REPLY: u8 = 0xAC;
        pub const UNICODE_SPEECH: u8 = 0xAD;
        pub const UNICODE_MESSAGE: u8 = 0xAE;
        pub const DEATH_ANIMATION: u8 = 0xAF;
        pub const DISPLAY_GUMP: u8 = 0xB0;
        pub const GUMP_RESPONSE: u8 = 0xB1;
        pub const CHAT_MESSAGE: u8 = 0xB2;
        pub const CHAT_COMMAND: u8 = 0xB3;
        pub const TARGET_OBJECT_LIST: u8 = 0xB4;
        pub const OPEN_CHAT: u8 = 0xB5;
        pub const OBJECT_HELP_REQUEST: u8 = 0xB6;
        pub const OBJECT_HELP: u8 = 0xB7;
        pub const CHARACTER_PROFILE: u8 = 0xB8;
        pub const SUPPORTED_FEATURES: u8 = 0xB9;
        pub const QUEST_ARROW: u8 = 0xBA;
        pub const ACCOUNT_ID: u8 = 0xBB;
        pub const SEASON: u8 = 0xBC;
        pub const CLIENT_VERSION: u8 = 0xBD;
        pub const ASSIST_VERSION: u8 = 0xBE;
        pub const EXTENDED_COMMAND: u8 = 0xBF;
        pub const HUED_EFFECT: u8 = 0xC0;
        pub const LOCALIZED_MESSAGE: u8 = 0xC1;
        pub const UNICODE_PROMPT: u8 = 0xC2;
        pub const HELP_QUEUE_REQUEST: u8 = 0xC3;
        pub const SEMIVISIBLE: u8 = 0xC4;
        pub const INVALID_MAP: u8 = 0xC5;
        pub const ENABLE_INVALID_MAP: u8 = 0xC6;
        pub const PARTICLE_EFFECT: u8 = 0xC7;
        pub const VIEW_RANGE: u8 = 0xC8;
        pub const TRIP_TIME: u8 = 0xC9;
        pub const USER_TRIP_TIME: u8 = 0xCA;
        pub const HELP_QUEUE_COUNT: u8 = 0xCB;
        pub const LOCALIZED_AFFIX: u8 = 0xCC;
        pub const ACCOUNT_LOGIN_EXTENDED: u8 = 0xCF;
        pub const CONFIGURATION_FILE: u8 = 0xD0;
        pub const LOGOUT_ACK: u8 = 0xD1;
        pub const MOBILE_MOVING_NEW: u8 = 0xD2;
        pub const MOBILE_INCOMING_NEW: u8 = 0xD3;
        pub const OPEN_BOOK_NEW: u8 = 0xD4;
        pub const OBJECT_PROPERTIES: u8 = 0xD6;
        pub const ENCODED_COMMAND: u8 = 0xD7;
        pub const CUSTOM_HOUSE: u8 = 0xD8;
        pub const CLIENT_METRICS: u8 = 0xD9;
        pub const MAHJONG: u8 = 0xDA;
        pub const CHARACTER_TRANSFER: u8 = 0xDB;
        pub const PROPERTY_LIST_INFO: u8 = 0xDC;
        pub const COMPRESSED_GUMP: u8 = 0xDD;
        pub const MOBILE_STATUS_CHANGE: u8 = 0xDE;
        pub const BUFF: u8 = 0xDF;
        pub const BUG_REPORT: u8 = 0xE0;
        pub const CLIENT_TYPE: u8 = 0xE1;
        pub const MOBILE_ANIMATION: u8 = 0xE2;
        pub const KR_ENCRYPTION_RESPONSE: u8 = 0xE3;
        pub const WAYPOINT: u8 = 0xE5;
        pub const REMOVE_WAYPOINT: u8 = 0xE6;
        pub const EQUIP_MACRO: u8 = 0xEC;
        pub const UNEQUIP_MACRO: u8 = 0xED;
        pub const LOGIN_SEED: u8 = 0xEF;
        pub const KRRIOS: u8 = 0xF0;
        pub const TIME_SYNC_REQUEST: u8 = 0xF1;
        pub const TIME_SYNC_RESPONSE: u8 = 0xF2;
        pub const WORLD_ITEM_SA: u8 = 0xF3;
        pub const CRASH_REPORT: u8 = 0xF4;
        pub const MAP_DISPLAY: u8 = 0xF5;
        pub const BOAT_MOVEMENT: u8 = 0xF6;
        pub const PACKET_LIST: u8 = 0xF7;
        pub const CREATE_CHARACTER: u8 = 0xF8;
        pub const OPEN_STORE: u8 = 0xFA;
        pub const PUBLIC_HOUSE_CONTENT: u8 = 0xFB;
        pub const ORION_MESSAGE: u8 = 0xFC;
        pub const LOGIN_DELAY: u8 = 0xFD;
        pub const RAZOR_HANDSHAKE: u8 = 0xFE;
    }
}

impl Opcode {
    pub fn packet_name(id: u8, direction: PacketType, version: [u8; 4]) -> Option<&'static str> {
        match (direction, id) {
            (PacketType::Incoming, Self::ATTACK_ENDED) if version >= [5, 0, 0, 1] => {
                Some("PET_WINDOW")
            }
            (PacketType::Outgoing, Self::MOVE_ACK) => Some("RESYNCHRONIZE"),
            (PacketType::Outgoing, Self::SKILLS) => Some("SKILL_LOCK"),
            (PacketType::Outgoing, Self::TARGET) => Some("TARGET_RESPONSE"),
            (PacketType::Outgoing, Self::MOBILE_NAME) => Some("NAME_REQUEST"),
            (PacketType::Outgoing, Self::ASCII_PROMPT) => Some("ASCII_PROMPT_RESPONSE"),
            (PacketType::Outgoing, Self::UNICODE_PROMPT) => Some("UNICODE_PROMPT_RESPONSE"),
            (PacketType::Outgoing, Self::LOGOUT_ACK) => Some("LOGOUT_REQUEST"),
            (PacketType::Outgoing, Self::OBJECT_PROPERTIES) => Some("QUERY_PROPERTIES"),
            (PacketType::Incoming, Self::VENDOR_BUY) => Some("CLOSE_VENDOR"),
            _ => Self::get_opcode_name(id),
        }
    }
}

// Total Classic client wire lengths, indexed by opcode. Zero denotes a
// variable packet with a big-endian u16 length including its three-byte header.
// Protocol reference: ClassicUO, Network/PacketsTable.cs.
#[rustfmt::skip]
const LENGTHS: [u16; 256] = [
    106,   5,   7,   0,   2,   5,   5,   7,  15,   5,  11,   7,   0,   3,   0,  61, // 0x00
    215,   0,   0,  10,   6,   9,   0,   0,   0,   0,   0,  37,   0,   5,   4,   8, // 0x10
     19,   8,   3,  26,   9,  21,   5,   2,   5,   1,   5,   2,   2,  17,  15,  10, // 0x20
      5,   0,   2,   2,  10, 653,   0,   8,   7,   9,   0,   0,   0,   2,  37,   0, // 0x30
    201,   0,   0, 553, 713,   5,   0,  11,  73,  93,   5,   9,   0,   0,   6,   2, // 0x40
      0,   0,   0,   2,  12,   1,  11, 110, 106,   0,   0,   4,   2,  73,   0,  49, // 0x50
      5,   9,  15,  13,   1,   4,   0,  21,   0,   0,   3,   9,  19,   3,  14,   0, // 0x60
     28,   0,   5,   2,   0,  35,  16,  17,   0,   9,   0,   2,   0,  13,   2,   0, // 0x70
     62,   0,   2,  39,  69,   2,   0,   0,  66,   0,   0,   0,  11,   0,   0,   0, // 0x80
     19,  65,   0,  99,   0,   9,   0,   2,   0,  30,   0, 258, 309,  51,   0,   0, // 0x90
      3,   9,   9,   9, 149,   0,   0,   4,   0,   0,   5,   0,   0,   0,   0,  13, // 0xA0
      0,   0,   0,   0,   0,  64,   9,   0,   0,   5,  10,   9,   3,   0,   0,   0, // 0xB0
     36,   0,   0,   0,   6, 203,   1,  49,   2,   6,   6,   7,   0,   1,   0,  78, // 0xC0
      0,   2,  25,   0,   0,   9,   0,   0,   0, 268,   0,   0,   9,   0,   0,   0, // 0xD0
      0,   0,  10,   0,   0,   0,   5,  12,  13,  75,   3,   0,   0,   0,  10,  21, // 0xE0
      0,   9,  25,  26,   0,  21,   0,   0, 106,   0,   1,   2,   0,   2,   0,   0, // 0xF0
];

pub(super) fn packet_length(opcode: u8, version: [u8; 4]) -> u16 {
    match opcode {
        0x0B if version < [5, 0, 0, 1] => 266,
        0x16 | 0x31 if version < [5, 0, 0, 1] => 1,
        0xE1 if version < [5, 0, 9, 0] => 9,
        0xE3 if version < [6, 0, 1, 3] => 77,
        0xE6..=0xEA if version < [6, 0, 1, 3] => 0,
        0x08 if version < [6, 0, 1, 7] => 14,
        Opcode::CONTAINER_ITEM if version < [6, 0, 1, 7] => 20,
        Opcode::SUPPORTED_FEATURES if version < [6, 0, 14, 2] => 3,
        0xEE if version < [7, 0, 0, 0] => 0,
        Opcode::OPEN_CONTAINER if version < [7, 0, 9, 0] => 7,
        0x99 if version < [7, 0, 9, 0] => 26,
        Opcode::QUEST_ARROW if version < [7, 0, 9, 0] => 6,
        0xF1 | 0xF2 if version < [7, 0, 9, 0] => 0,
        Opcode::WORLD_ITEM_SA if version < [7, 0, 9, 0] => 24,
        0x00 if version < [7, 0, 18, 0] => 104,
        0xFA | 0xFB if version < [7, 0, 64, 0] => 0,
        0xD5 | Opcode::LOGIN_DELAY if version < [7, 0, 104, 0] => 0,
        _ => LENGTHS[opcode as usize],
    }
}
