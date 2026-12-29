use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Both svc_nop and svc_choke are single-byte markers with no payload.
command_handler!(|_d, _s| Ok(json!({})));
