use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// SV_WriteClientdataToMessage returns immediately for a proxy. All three
// services are single-byte markers with no additional payload.
command_handler!(|_d, _s| Ok(json!({})));
