use super::super::decode::handler;
use super::types::{Layout, batch};

// Deletion identifies an instance in the source cell, not a base record.
handler!(|d| batch(d, Layout::Cell, |d| { d.reference() }));
