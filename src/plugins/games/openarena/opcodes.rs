// Client and server opcodes share numbers but have different meanings.
// Each sequenced message ends with its direction's EOF opcode.
macro_rules! opcodes {
    ($direction:ident { $($name:ident = $opcode:literal),+ $(,)? }) => {
        pub struct $direction;

        impl $direction {
            $(pub const $name: u8 = $opcode;)+

            pub fn get_opcode_name(opcode: u8) -> Option<&'static str> {
                match opcode {
                    $(Self::$name => Some(stringify!($name)),)+
                    _ => None,
                }
            }
        }
    };
}

opcodes! {
    ServerOpcode {
        SVC_NOP = 1,
        SVC_GAMESTATE = 2,
        SVC_CONFIGSTRING = 3,
        SVC_BASELINE = 4,
        SVC_SERVER_COMMAND = 5,
        SVC_DOWNLOAD = 6,
        SVC_SNAPSHOT = 7,
        SVC_EOF = 8,
        SVC_VOIP_SPEEX = 9,
        SVC_VOIP_OPUS = 10,
    }
}

opcodes! {
    ClientOpcode {
        CLC_NOP = 1,
        CLC_MOVE = 2,
        CLC_MOVE_NO_DELTA = 3,
        CLC_CLIENT_COMMAND = 4,
        CLC_EOF = 5,
        CLC_VOIP_SPEEX = 6,
        CLC_VOIP_OPUS = 7,
    }
}
