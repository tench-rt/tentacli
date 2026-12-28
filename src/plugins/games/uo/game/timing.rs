use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::{opcodes::Opcode, protocol};

use super::processors::Decode;

// PING carries a single sequence byte. Trip time uses a separate millisecond counter.
pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::PING => |packet, _| Ping::unpack(packet).map(drop),
        Opcode::TRIP_TIME
        | Opcode::USER_TRIP_TIME
        | Opcode::TIME_SYNC_REQUEST
        | Opcode::TIME_SYNC_RESPONSE => protocol::inspect,
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ping {
    sequence: u8,
}
