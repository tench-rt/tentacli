use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// HLTV Server::ParseNop treats these obsolete service numbers as empty.
// Modern damage notifications are registered DLL messages.
command_handler!(|_d, _s| Ok(json!({})));
