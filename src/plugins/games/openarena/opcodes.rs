use super::super::opcodes::opcodes;

// The -1 connectionless prefix is followed by a case-insensitive ASCII token.
// The reader normalizes it before looking up the display name and handler.
opcodes! {
    pub struct ConnectionlessOpcode(&str) {
        pub const GET_CHALLENGE: &'static str = "getchallenge";
        pub const CHALLENGE_RESPONSE: &'static str = "challengeresponse";
        pub const CONNECT: &'static str = "connect";
        pub const CONNECT_RESPONSE: &'static str = "connectresponse";
        pub const PRINT: &'static str = "print";
        pub const DISCONNECT: &'static str = "disconnect";
        pub const INFO_RESPONSE: &'static str = "inforesponse";
        pub const STATUS_RESPONSE: &'static str = "statusresponse";
    }
}

// Client and server opcodes share numbers but have different meanings.
// Each sequenced message ends with its direction's EOF opcode.
opcodes! {
    pub struct ServerOpcode(u8) {
        pub const SVC_NOP: u8 = 1;
        pub const SVC_GAMESTATE: u8 = 2;
        pub const SVC_CONFIGSTRING: u8 = 3;
        pub const SVC_BASELINE: u8 = 4;
        pub const SVC_SERVER_COMMAND: u8 = 5;
        pub const SVC_DOWNLOAD: u8 = 6;
        pub const SVC_SNAPSHOT: u8 = 7;
        pub const SVC_EOF: u8 = 8;
        pub const SVC_VOIP_SPEEX: u8 = 9;
        pub const SVC_VOIP_OPUS: u8 = 10;
    }
}

opcodes! {
    pub struct ClientOpcode(u8) {
        pub const CLC_NOP: u8 = 1;
        pub const CLC_MOVE: u8 = 2;
        pub const CLC_MOVE_NO_DELTA: u8 = 3;
        pub const CLC_CLIENT_COMMAND: u8 = 4;
        pub const CLC_EOF: u8 = 5;
        pub const CLC_VOIP_SPEEX: u8 = 6;
        pub const CLC_VOIP_OPUS: u8 = 7;
    }
}
