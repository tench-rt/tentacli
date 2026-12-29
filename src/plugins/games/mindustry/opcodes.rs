use super::super::opcodes::opcodes;

// Net's static initializer registers the stream packets first. The remaining
// byte IDs follow gen.Call.registerPackets in the official v8 build 160.9.
opcodes! {
    pub struct Opcode(u8) {
        pub const STREAM_BEGIN: u8 = 0;
        pub const STREAM_CHUNK: u8 = 1;
        pub const WORLD_STREAM: u8 = 2;
        pub const CONNECT_PACKET: u8 = 3;
        pub const ASSET_REQUIREMENT_STREAM: u8 = 4;
        pub const ASSET_STREAM: u8 = 5;
        pub const TEXTURE_STREAM: u8 = 6;
        pub const ADMIN_REQUEST: u8 = 7;
        pub const ANNOUNCE: u8 = 8;
        pub const ASSEMBLER_DRONE_SPAWNED: u8 = 9;
        pub const ASSEMBLER_UNIT_SPAWNED: u8 = 10;
        pub const AUTO_DOOR_TOGGLE: u8 = 11;
        pub const BEGIN_BREAK: u8 = 12;
        pub const BEGIN_PLACE: u8 = 13;
        pub const BLOCK_SNAPSHOT: u8 = 14;
        pub const BUILD_DESTROYED: u8 = 15;
        pub const BUILD_HEALTH_UPDATE: u8 = 16;
        pub const BUILDING_CONTROL_SELECT: u8 = 17;
        pub const CLEAR_ITEMS: u8 = 18;
        pub const CLEAR_LIQUIDS: u8 = 19;
        pub const CLEAR_OBJECTIVES: u8 = 20;
        pub const CLIENT_BINARY_PACKET_RELIABLE: u8 = 21;
        pub const CLIENT_BINARY_PACKET_UNRELIABLE: u8 = 22;
        pub const CLIENT_LOGIC_DATA_RELIABLE: u8 = 23;
        pub const CLIENT_LOGIC_DATA_UNRELIABLE: u8 = 24;
        pub const CLIENT_PACKET_RELIABLE: u8 = 25;
        pub const CLIENT_PACKET_UNRELIABLE: u8 = 26;
        pub const CLIENT_PLAN_SNAPSHOT: u8 = 27;
        pub const CLIENT_PLAN_SNAPSHOT_RECEIVED: u8 = 28;
        pub const CLIENT_SNAPSHOT: u8 = 29;
        pub const COMMAND_BUILDING: u8 = 30;
        pub const COMMAND_UNITS: u8 = 31;
        pub const COMPLETE_OBJECTIVE: u8 = 32;
        pub const CONNECT: u8 = 33;
        pub const CONNECT_CONFIRM: u8 = 34;
        pub const CONSTRUCT_FINISH: u8 = 35;
        pub const COPY_TO_CLIPBOARD: u8 = 36;
        pub const CREATE_BULLET: u8 = 37;
        pub const CREATE_MARKER: u8 = 38;
        pub const CREATE_WEATHER: u8 = 39;
        pub const DEBUG_STATUS_CLIENT: u8 = 40;
        pub const DEBUG_STATUS_CLIENT_UNRELIABLE: u8 = 41;
        pub const DECONSTRUCT_FINISH: u8 = 42;
        pub const DELETE_PLANS: u8 = 43;
        pub const DESTROY_PAYLOAD: u8 = 44;
        pub const DROP_ITEM: u8 = 45;
        pub const EFFECT: u8 = 46;
        pub const EFFECT_2: u8 = 47;
        pub const EFFECT_RELIABLE: u8 = 48;
        pub const ENTITY_SNAPSHOT: u8 = 49;
        pub const FILL_TILE_BLOCKS: u8 = 50;
        pub const FILL_TILE_FLOORS: u8 = 51;
        pub const FILL_TILE_OVERLAYS: u8 = 52;
        pub const FOLLOW_UP_MENU: u8 = 53;
        pub const GAME_OVER: u8 = 54;
        pub const HIDDEN_SNAPSHOT: u8 = 55;
        pub const HIDE_FOLLOW_UP_MENU: u8 = 56;
        pub const HIDE_HUD_TEXT: u8 = 57;
        pub const HIDE_MENU_BUILDER: u8 = 58;
        pub const INFO_MESSAGE: u8 = 59;
        pub const INFO_POPUP: u8 = 60;
        pub const INFO_POPUP_2: u8 = 61;
        pub const INFO_POPUP_RELIABLE: u8 = 62;
        pub const INFO_POPUP_RELIABLE_2: u8 = 63;
        pub const INFO_TOAST: u8 = 64;
        pub const KICK: u8 = 65;
        pub const KICK_2: u8 = 66;
        pub const LABEL: u8 = 67;
        pub const LABEL_2: u8 = 68;
        pub const LABEL_3: u8 = 69;
        pub const LABEL_RELIABLE: u8 = 70;
        pub const LABEL_RELIABLE_2: u8 = 71;
        pub const LABEL_RELIABLE_3: u8 = 72;
        pub const LANDING_PAD_LANDED: u8 = 73;
        pub const LOGIC_EXPLOSION: u8 = 74;
        pub const MENU: u8 = 75;
        pub const MENU_BUILDER: u8 = 76;
        pub const MENU_BUILDER_CHOOSE: u8 = 77;
        pub const MENU_BUILDER_UPDATE: u8 = 78;
        pub const MENU_CHOOSE: u8 = 79;
        pub const OPEN_URI: u8 = 80;
        pub const PAYLOAD_DROPPED: u8 = 81;
        pub const PICKED_BUILD_PAYLOAD: u8 = 82;
        pub const PICKED_UNIT_PAYLOAD: u8 = 83;
        pub const PING: u8 = 84;
        pub const PING_LOCATION: u8 = 85;
        pub const PING_RESPONSE: u8 = 86;
        pub const PLAY_MUSIC: u8 = 87;
        pub const PLAYER_DISCONNECT: u8 = 88;
        pub const PLAYER_SPAWN: u8 = 89;
        pub const REMOVE_MARKER: u8 = 90;
        pub const REMOVE_QUEUE_BLOCK: u8 = 91;
        pub const REMOVE_TILE: u8 = 92;
        pub const REMOVE_WORLD_LABEL: u8 = 93;
        pub const REQUEST_ASSETS: u8 = 94;
        pub const REQUEST_BLOCK_SNAPSHOT: u8 = 95;
        pub const REQUEST_BUILD_PAYLOAD: u8 = 96;
        pub const REQUEST_DEBUG_STATUS: u8 = 97;
        pub const REQUEST_DROP_PAYLOAD: u8 = 98;
        pub const REQUEST_ITEM: u8 = 99;
        pub const REQUEST_UNIT_PAYLOAD: u8 = 100;
        pub const REQUEST_WORLD: u8 = 101;
        pub const RESEARCHED: u8 = 102;
        pub const ROTATE_BLOCK: u8 = 103;
        pub const SECTOR_CAPTURE: u8 = 104;
        pub const SEND_CHAT_MESSAGE: u8 = 105;
        pub const SEND_MESSAGE: u8 = 106;
        pub const SEND_MESSAGE_2: u8 = 107;
        pub const SERVER_BINARY_PACKET_RELIABLE: u8 = 108;
        pub const SERVER_BINARY_PACKET_UNRELIABLE: u8 = 109;
        pub const SERVER_PACKET_RELIABLE: u8 = 110;
        pub const SERVER_PACKET_UNRELIABLE: u8 = 111;
        pub const SET_CAMERA_POSITION: u8 = 112;
        pub const SET_FLAG: u8 = 113;
        pub const SET_FLOOR: u8 = 114;
        pub const SET_HUD_TEXT: u8 = 115;
        pub const SET_HUD_TEXT_RELIABLE: u8 = 116;
        pub const SET_ITEM: u8 = 117;
        pub const SET_ITEMS: u8 = 118;
        pub const SET_LIQUID: u8 = 119;
        pub const SET_LIQUIDS: u8 = 120;
        pub const SET_MAP_AREA: u8 = 121;
        pub const SET_OBJECTIVES: u8 = 122;
        pub const SET_OVERLAY: u8 = 123;
        pub const SET_PLAYER_TEAM_EDITOR: u8 = 124;
        pub const SET_POSITION: u8 = 125;
        pub const SET_RULE: u8 = 126;
        pub const SET_RULES: u8 = 127;
        pub const SET_TEAM: u8 = 128;
        pub const SET_TEAMS: u8 = 129;
        pub const SET_TILE: u8 = 130;
        pub const SET_TILE_BLOCKS: u8 = 131;
        pub const SET_TILE_FLOORS: u8 = 132;
        pub const SET_TILE_ITEMS: u8 = 133;
        pub const SET_TILE_LIQUIDS: u8 = 134;
        pub const SET_TILE_OVERLAYS: u8 = 135;
        pub const SET_UNIT_COMMAND: u8 = 136;
        pub const SET_UNIT_STANCE: u8 = 137;
        pub const SOUND: u8 = 138;
        pub const SOUND_AT: u8 = 139;
        pub const SPAWN_EFFECT: u8 = 140;
        pub const STATE_SNAPSHOT: u8 = 141;
        pub const SYNC_VARIABLE: u8 = 142;
        pub const TAKE_ITEMS: u8 = 143;
        pub const TEXT_INPUT: u8 = 144;
        pub const TEXT_INPUT_2: u8 = 145;
        pub const TEXT_INPUT_RESULT: u8 = 146;
        pub const TILE_CONFIG: u8 = 147;
        pub const TILE_TAP: u8 = 148;
        pub const TRACE_INFO: u8 = 149;
        pub const TRANSFER_INVENTORY: u8 = 150;
        pub const TRANSFER_ITEM_EFFECT: u8 = 151;
        pub const TRANSFER_ITEM_TO: u8 = 152;
        pub const TRANSFER_ITEM_TO_UNIT: u8 = 153;
        pub const UNIT_BLOCK_SPAWN: u8 = 154;
        pub const UNIT_BUILDING_CONTROL_SELECT: u8 = 155;
        pub const UNIT_CAP_DEATH: u8 = 156;
        pub const UNIT_CLEAR: u8 = 157;
        pub const UNIT_CONTROL: u8 = 158;
        pub const UNIT_DEATH: u8 = 159;
        pub const UNIT_DESPAWN: u8 = 160;
        pub const UNIT_DESTROY: u8 = 161;
        pub const UNIT_ENTERED_PAYLOAD: u8 = 162;
        pub const UNIT_ENV_DEATH: u8 = 163;
        pub const UNIT_SAFE_DEATH: u8 = 164;
        pub const UNIT_SPAWN: u8 = 165;
        pub const UNIT_TETHER_BLOCK_SPAWNED: u8 = 166;
        pub const UPDATE_GAME_OVER: u8 = 167;
        pub const UPDATE_MARKER: u8 = 168;
        pub const UPDATE_MARKER_TEXT: u8 = 169;
        pub const UPDATE_MARKER_TEXTURE: u8 = 170;
        pub const WARNING_TOAST: u8 = 171;
        pub const WORLD_DATA_BEGIN: u8 = 172;
    }
}

impl Opcode {
    // Numbered overloads in Call.registerPackets have otherwise identical names.
    pub(super) fn meaning(id: u8) -> Option<&'static str> {
        Some(match id {
            Self::SEND_MESSAGE_2 => "Chat with unformatted text and sender",
            Self::EFFECT_2 => "Visual effect with additional object data",
            Self::INFO_POPUP_2 | Self::INFO_POPUP_RELIABLE_2 => "Popup with a replaceable ID",
            Self::LABEL_2 | Self::LABEL_RELIABLE_2 => "World label with an ID",
            Self::LABEL_3 | Self::LABEL_RELIABLE_3 => "World label with ID and style flags",
            Self::TEXT_INPUT_2 => "Text prompt with an empty-input policy",
            Self::KICK_2 => "Disconnect by KickReason ordinal",
            _ => return None,
        })
    }
}

// ArcNetProvider.PacketSerializer reserves 0xfe for a second dispatch byte.
// Keep both bytes in the header to distinguish framework traffic from game RPCs.
opcodes! {
    pub struct Framework(u16) {
        pub const PING: u16 = 0xfe00;
        pub const DISCOVER_HOST: u16 = 0xfe01;
        pub const KEEP_ALIVE: u16 = 0xfe02;
        pub const REGISTER_UDP: u16 = 0xfe03;
        pub const REGISTER_TCP: u16 = 0xfe04;
    }
}
