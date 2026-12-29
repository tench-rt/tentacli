use anymap2::Map;
use async_broadcast::RecvError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::task::JoinHandle;

use super::reconnect::DisconnectReason;
use crate::client::packet::Packet;

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum MsgType {
    Success,
    Error,
    #[default]
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub msg_type: MsgType,
    pub text: String,
}

pub type Task = JoinHandle<anyhow::Result<()>>;
pub type ServerLabel = &'static str;

pub type Callback =
    Box<dyn FnOnce(Vec<usize>) -> anyhow::Result<Vec<HandlerOutput>> + Send + Sync + 'static>;

pub type CtxMap = Map<dyn anymap2::any::Any + Send + Sync>;
pub type ContextCallback = Box<dyn FnOnce(&mut CtxMap) + Sync + Send>;

#[derive(Clone)]
pub struct ChoiceItems(pub Arc<Vec<String>>);

impl ChoiceItems {
    pub fn iter(&self) -> std::slice::Iter<'_, String> {
        self.0.iter()
    }

    pub fn get(&self, idx: usize) -> Option<&String> {
        self.0.get(idx)
    }
}

impl Serialize for ChoiceItems {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ChoiceItems {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let vec = Vec::<String>::deserialize(deserializer)?;
        Ok(ChoiceItems(Arc::new(vec)))
    }
}

#[non_exhaustive]
pub enum Request {
    /// Suspend the initialization timeout while the protocol requires a wait.
    PauseInitialization,
    /// Continue with the time remaining before the pause.
    ResumeInitialization,
    /// Current session has finished its protocol handshake.
    Ready,
    /// End this session and ask its network plugin how to recover.
    Disconnect(u32),
    /// Close the named connection and cancel its retries.
    Drop(ServerLabel),
    /// Open the named connection at the supplied address.
    Connect(ServerLabel, String),
    /// Pause this handler chain until Echo::Choose completes the callback.
    InitChoice(ChoiceItems, Option<Callback>),
    /// Apply a one-shot update to the shared context.
    SetContext(Option<ContextCallback>),
}

impl Request {
    pub(crate) fn command(&self) -> Option<(ServerLabel, Echo)> {
        match self {
            Self::Connect(label, addr) => Some((label, Echo::Connect(addr.clone()))),
            Self::Drop(label) => Some((label, Echo::Drop)),
            _ => None,
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone)]
pub enum Echo {
    /// Return the selected indices to the current choice callback.
    Choose(Vec<usize>),
    /// Start a new attempt using this address.
    Connect(String),
    /// Restart at the last configured or explicitly provided address.
    Reconnect,
    /// Stop the active attempt or retry timer and wait for an explicit command.
    Drop,
}

#[non_exhaustive]
pub enum HandlerOutput {
    /// Transport established. Protocol readiness is a separate Request::Ready.
    Connected,
    /// Reports the end of one attempt. NetworkPlugin::connect handles any retry.
    Disconnected {
        /// Why the attempt ended.
        reason: DisconnectReason,
        /// The next target and delay, if automatic recovery was scheduled.
        retry: Option<(ServerLabel, std::time::Duration)>,
    },
    /// Control requests returned by packet handlers and builders.
    Requests(Vec<Request>),
    /// Incoming packets or packets submitted for transmission.
    Packets(Vec<Packet>),
    /// Human-readable messages for observers.
    Messages(Vec<Message>),
}

static HO_SEQ: AtomicU64 = AtomicU64::new(0);

#[inline]
fn next_seq() -> u64 {
    HO_SEQ.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct OrderedOutput {
    seq: u64,
    #[cfg(feature = "tui")]
    pub(crate) objects: Option<Arc<Vec<super::objects::PacketObjects>>>,
    #[cfg(any(feature = "tui", feature = "replay"))]
    pub(crate) timestamp_ms: i64,
    pub label: ServerLabel,
    pub outputs: Arc<Vec<HandlerOutput>>,
}

impl OrderedOutput {
    pub fn new(label: ServerLabel, outputs: Arc<Vec<HandlerOutput>>) -> Self {
        Self {
            seq: next_seq(),
            #[cfg(feature = "tui")]
            objects: None,
            #[cfg(any(feature = "tui", feature = "replay"))]
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            label,
            outputs,
        }
    }
}

pub struct OrderedReceiver {
    broadcast_rx: async_broadcast::Receiver<OrderedOutput>,
    buffer: BTreeMap<u64, OrderedOutput>,
    next: Option<u64>,
}

impl OrderedReceiver {
    pub fn new(broadcast_rx: async_broadcast::Receiver<OrderedOutput>) -> Self {
        Self {
            broadcast_rx,
            buffer: BTreeMap::new(),
            next: None,
        }
    }

    pub async fn recv(&mut self) -> Result<OrderedOutput, RecvError> {
        loop {
            if let Some(next) = self.next
                && let Some(entry) = self.buffer.remove(&next)
            {
                self.next = Some(next + 1);
                return Ok(entry);
            }

            let msg = match self.broadcast_rx.recv().await {
                Err(RecvError::Overflowed(skipped)) => {
                    // A missing sequence cannot arrive later after a queue overflow.
                    self.buffer.clear();
                    self.next = None;
                    return Err(RecvError::Overflowed(skipped));
                }
                result => result?,
            };

            let seq = msg.seq;
            self.buffer.insert(seq, msg);

            if self.next.is_none() {
                self.next = self.buffer.keys().next().copied();
            }

            // soft-fail protection
            const MAX: usize = 256;
            if self.buffer.len() > MAX {
                self.next = self.buffer.keys().next().copied();
            }
        }
    }
}
