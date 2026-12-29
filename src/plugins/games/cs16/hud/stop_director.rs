use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// ClientCommand sends this empty marker for OBS_CHASE_FREE to
// switch off the spectator camera's automatic director.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Stop auto-director"})));
