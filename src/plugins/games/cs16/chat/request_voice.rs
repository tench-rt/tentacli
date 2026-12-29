use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// CVoiceGameMgr requests VModEnable with an empty message. An HLTV
// observer already advertises disabled voice during sign-on.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Request voice settings"})));
