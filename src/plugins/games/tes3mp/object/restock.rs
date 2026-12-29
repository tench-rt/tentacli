use super::super::decode::handler;
use super::types::{Layout, batch};

// The restock request names the merchant. Contents arrive separately.
handler!(|d| batch(d, Layout::Cell, |d| { d.reference() }));
