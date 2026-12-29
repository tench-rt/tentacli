use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use super::super::decode::handler;
use crate::client::prelude::*;

// BasePlayer::CharGenState is a raw C++ aggregate. The final bool is one
// byte followed by three alignment bytes, not a BitStream boolean.
#[derive(BinRead, Serialize, FieldsMetadata)]
struct Stage {
    current: i32,
    end: i32,
    finished: u8,
    #[serde(skip)]
    _padding: [u8; 3],
}

handler!(|d| Ok(
    json!({"character_generation": d.record::<Stage, 12>("character_generation", false)?})
));
