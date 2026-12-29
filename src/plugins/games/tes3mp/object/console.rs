use super::super::decode::handler;
use super::types::{Layout, batch};

// The server command is display data only. It can have zero targets.
handler!(|d| batch(d, Layout::Console, |d| { d.subject() }));
