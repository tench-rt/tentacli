use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::prelude::*;
use crate::plugins::games::terraria::config::Connection;

// Only on a live TCP attempt. Replaying a server's handshake cannot start
// pings, expose a password or queue a second login.
pub(crate) struct Live {
    pub config: Connection,
    pub phase: Phase,
    pub packets: Sender<Vec<Packet>>,
    pub cancel: CancellationToken,
}

#[derive(PartialEq, Eq)]
pub(crate) enum Phase {
    Hello,
    Password,
    World(u8),
    Sections(u8),
    Spawned,
    Ready,
}

pub(super) fn reject(reason: &str) -> Vec<HandlerOutput> {
    vec![
        HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Error,
            text: format!("Terraria disconnected: {reason}"),
        }]),
        HandlerOutput::Requests(vec![Request::Disconnect(2)]),
    ]
}
