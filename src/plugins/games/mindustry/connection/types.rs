use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

// arc.net.FrameworkMessage.RegisterTCP assigns the connection ID. The TCP
// confirmation of RegisterUDP has this layout too, with a zero ID.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Registration {
    // Transport correlation value. This ID exists before any in-game player is assigned.
    pub connection_id: i32,
}

// The game latency RPCs carry milliseconds in a Java long. Arc probes
// use a separate two-byte framework opcode and a 32-bit id.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Clock {
    // Timestamp to echo unchanged. The requester computes elapsed time.
    time_ms: i64,
}

pub(super) fn disconnect(code: u8, reason: &str) -> Vec<HandlerOutput> {
    vec![
        HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Error,
            text: format!("Mindustry disconnected: {reason}"),
        }]),
        HandlerOutput::Requests(vec![Request::Disconnect(u32::from(code))]),
    ]
}
