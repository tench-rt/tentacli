//! TEN v1 stores ordered, timestamped records in independently compressed blocks.
//! See FORMAT.md for the layout. Stream IDs, tags and payloads belong to the caller.

mod reader;
mod writer;

use std::io::{self, ErrorKind};
use std::ops::Range;

pub use reader::{Block, Reader};
pub use writer::{Checkpoint, Writer};

const MAGIC: &[u8; 4] = b"TEN\x01";
const BLOCK: &[u8; 4] = b"BLK1";
const END: &[u8; 4] = b"TEND";
const HEADER_SIZE: u64 = 16;
const BLOCK_HEADER: usize = 20;
const ENTRY_SIZE: usize = 32;
const FOOTER_SIZE: u64 = 12;
const RECORD_HEADER: usize = 15;

// Bound allocations even for a damaged file. A single large record may occupy
// a block of its own. Normal blocks close much sooner (see Writer).
const MAX_PLAIN: usize = 32 * 1024 * 1024;
const MAX_PACKED: usize = MAX_PLAIN + 1024 * 1024;
const MAX_BLOCKS: usize = 1 << 20;

/// Milliseconds since the start of this file. Equal times preserve insertion order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    pub elapsed_ms: u64,
    pub stream: u16,
    pub tag: u8,
    pub data: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub first_ms: u64,
    pub last_ms: u64,
    pub offset: u64,
    pub first_record: u64,
}

/// Candidate blocks for a half-open time interval. Inspect the records at both edges.
pub fn blocks_in(index: &[IndexEntry], times: Range<u64>) -> Range<usize> {
    if times.is_empty() {
        return 0..0;
    }
    index.partition_point(|entry| entry.last_ms < times.start)
        ..index.partition_point(|entry| entry.first_ms < times.end)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap())
}

fn long(bytes: &[u8]) -> u64 {
    u64::from_le_bytes(bytes[..8].try_into().unwrap())
}

#[cfg(test)]
mod tests;
