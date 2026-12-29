use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// Both notifications have no body in CS 1.6. A HUD reset can occur
// on a single respawn and does not reset the world or round.
command_handler!(|_d, _s| Ok(json!({})));
