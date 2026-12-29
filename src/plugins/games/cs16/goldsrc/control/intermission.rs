use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// The marker ends active play without additional payload.
command_handler!(|_d, _s| Ok(json!({"opcode_meaning":"Intermission"})));
