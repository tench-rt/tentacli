use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// This empty notification closes the buy interface for the recipient.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Close buy menu"})));
