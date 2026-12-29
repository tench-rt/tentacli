use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// The DLL requests the normal camera. There is no client camera to control.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Restore view mode"})));
