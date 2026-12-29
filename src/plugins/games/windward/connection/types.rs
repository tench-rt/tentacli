use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::prelude::*;
use crate::plugins::games::windward::config::Connection;

// This context is only present on a real socket. Replay consumes the
// recorded responses without scheduling pings or answering a second time.
pub(crate) struct Live {
    pub config: Connection,
    pub phase: Phase,
    pub packets: Sender<Vec<Packet>>,
    pub cancel: CancellationToken,
}

impl Live {
    pub fn new(
        config: Connection,
        packets: Sender<Vec<Packet>>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            config,
            phase: Phase::Hello,
            packets,
            cancel,
        }
    }
}

#[derive(PartialEq, Eq)]
pub(crate) enum Phase {
    Hello,
    Directory,
    Map,
    Zones,
    Entering,
    Ready,
}

pub(crate) fn reject(reason: &str) -> Vec<HandlerOutput> {
    vec![
        HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Error,
            text: format!("Windward: {reason}"),
        }]),
        HandlerOutput::Requests(vec![Request::Disconnect(1)]),
    ]
}
