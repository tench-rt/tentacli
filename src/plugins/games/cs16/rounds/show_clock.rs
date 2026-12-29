use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// The zero-length ShowTimer toggles the HUD clock and carries no duration.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Show round clock"})));
