// Protocol 48, ReHLDS engine/net.h. Game DLL messages are registered by
// SVC_NEWUSERMSG at run time, so only engine commands have fixed byte IDs.
use crate::plugins::games::opcodes::opcodes;

opcodes! {
    pub struct Service(u8) {
        pub const SVC_BAD: u8 = 0;
        pub const SVC_NOP: u8 = 1;
        pub const SVC_DISCONNECT: u8 = 2;
        pub const SVC_EVENT: u8 = 3;
        pub const SVC_VERSION: u8 = 4;
        pub const SVC_SETVIEW: u8 = 5;
        pub const SVC_SOUND: u8 = 6;
        pub const SVC_TIME: u8 = 7;
        pub const SVC_PRINT: u8 = 8;
        pub const SVC_STUFFTEXT: u8 = 9;
        pub const SVC_SETANGLE: u8 = 10;
        pub const SVC_SERVERINFO: u8 = 11;
        pub const SVC_LIGHTSTYLE: u8 = 12;
        pub const SVC_UPDATEUSERINFO: u8 = 13;
        pub const SVC_DELTADESCRIPTION: u8 = 14;
        pub const SVC_CLIENTDATA: u8 = 15;
        pub const SVC_STOPSOUND: u8 = 16;
        pub const SVC_PINGS: u8 = 17;
        pub const SVC_PARTICLE: u8 = 18;
        pub const SVC_DAMAGE: u8 = 19;
        pub const SVC_SPAWNSTATIC: u8 = 20;
        pub const SVC_EVENT_RELIABLE: u8 = 21;
        pub const SVC_SPAWNBASELINE: u8 = 22;
        pub const SVC_TEMP_ENTITY: u8 = 23;
        pub const SVC_SETPAUSE: u8 = 24;
        pub const SVC_SIGNONNUM: u8 = 25;
        pub const SVC_CENTERPRINT: u8 = 26;
        pub const SVC_KILLEDMONSTER: u8 = 27;
        pub const SVC_FOUNDSECRET: u8 = 28;
        pub const SVC_SPAWNSTATICSOUND: u8 = 29;
        pub const SVC_INTERMISSION: u8 = 30;
        pub const SVC_FINALE: u8 = 31;
        pub const SVC_CDTRACK: u8 = 32;
        pub const SVC_RESTORE: u8 = 33;
        pub const SVC_CUTSCENE: u8 = 34;
        pub const SVC_WEAPONANIM: u8 = 35;
        pub const SVC_DECALNAME: u8 = 36;
        pub const SVC_ROOMTYPE: u8 = 37;
        pub const SVC_ADDANGLE: u8 = 38;
        pub const SVC_NEWUSERMSG: u8 = 39;
        pub const SVC_PACKETENTITIES: u8 = 40;
        pub const SVC_DELTAPACKETENTITIES: u8 = 41;
        pub const SVC_CHOKE: u8 = 42;
        pub const SVC_RESOURCELIST: u8 = 43;
        pub const SVC_NEWMOVEVARS: u8 = 44;
        pub const SVC_RESOURCEREQUEST: u8 = 45;
        pub const SVC_CUSTOMIZATION: u8 = 46;
        pub const SVC_CROSSHAIRANGLE: u8 = 47;
        pub const SVC_SOUNDFADE: u8 = 48;
        pub const SVC_FILETXFERFAILED: u8 = 49;
        pub const SVC_HLTV: u8 = 50;
        pub const SVC_DIRECTOR: u8 = 51;
        pub const SVC_VOICEINIT: u8 = 52;
        pub const SVC_VOICEDATA: u8 = 53;
        pub const SVC_SENDEXTRAINFO: u8 = 54;
        pub const SVC_TIMESCALE: u8 = 55;
        pub const SVC_RESOURCELOCATION: u8 = 56;
        pub const SVC_SENDCVARVALUE: u8 = 57;
        pub const SVC_SENDCVARVALUE2: u8 = 58;
        pub const SVC_EXEC: u8 = 59;
    }
}

opcodes! {
    pub struct Client(u8) {
        pub const CLC_NOP: u8 = 1;
        pub const CLC_MOVE: u8 = 2;
        pub const CLC_STRINGCMD: u8 = 3;
        pub const CLC_DELTA: u8 = 4;
        pub const CLC_RESOURCELIST: u8 = 5;
        pub const CLC_FILECONSISTENCY: u8 = 7;
    }
}

opcodes! {
    pub struct Connectionless(&str) {
        pub const GETCHALLENGE: &'static str = "getchallenge";
        pub const CONNECT: &'static str = "connect";
        pub const S2C_CHALLENGE: &'static str = "A";
        pub const S2C_CONNECTION: &'static str = "B";
        pub const S2C_REJECT: &'static str = "9";
        pub const S2C_REJECT_BADPASSWORD: &'static str = "8";
        pub const A2A_PRINT: &'static str = "l";
    }
}
