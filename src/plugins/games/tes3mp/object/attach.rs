use super::super::decode::handler;
use super::types::{Layout, batch};

// In 0.8.1 PacketObjectAttach contains only the attached reference.
handler!(|d| batch(d, Layout::Cell, |d| { d.reference() }));
