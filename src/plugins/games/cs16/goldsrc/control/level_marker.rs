use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Legacy single-player progress markers have no body.
command_handler!(|_d, _s| Ok(json!({})));
