use std::collections::HashSet;
use std::fs::File;

use anyhow::{Result, ensure};
use chrono::{Local, NaiveDateTime, TimeZone};
use memchr::memchr;
use memchr::memmem::find;
use std::io::{BufRead, BufReader, Read};

pub struct WorldLogReader {
    input: BufReader<File>,
    block: Vec<u8>,
    next_header: Vec<u8>,
    opcode_filter: Vec<Vec<u8>>,
    dedup_enabled: bool,
    payload_buffer: Vec<u8>,
    current_second: Option<i64>,
    seen_in_second: HashSet<u64>,
}

pub struct LogPacket {
    pub timestamp_ms: Option<i64>,
    pub outgoing: bool,
    pub opcode: u16,
    pub payload: Vec<u8>,
}

impl LogPacket {
    pub fn into_packet(self) -> crate::client::prelude::Packet {
        use crate::client::prelude::{Packet, PacketType};
        use crate::plugins::games::wow::wotlk::opcodes::Opcode;

        let mut packet = Packet::default();
        if self.outgoing {
            packet.set_type(PacketType::Outgoing);
            packet.set_opcode(u32::from(self.opcode).into());
            packet.set_packet_size(self.payload.len() + 6);
        } else {
            packet.set_opcode(self.opcode.into());
            packet.set_packet_size(
                self.payload.len() + 4 + usize::from(self.payload.len() + 2 >= 0x8000),
            );
            // Some World.log exporters keep the compressed opcode after expanding
            // the body. Byte 4 then holds the first update type (0..=5), which
            // cannot be the first byte of a zlib stream (low nibble 8).
            if self.opcode == Opcode::SMSG_COMPRESSED_UPDATE_OBJECT
                && self.payload.get(4).is_some_and(|kind| *kind <= 5)
            {
                packet.metadata.decompressed = true;
            }
        }
        packet.set_packet_name(Opcode::get_opcode_name(self.opcode.into()).unwrap_or_default());
        packet.set_body(self.payload);
        packet
    }
}

impl WorldLogReader {
    pub fn open(path: &str, opcode_filter: &[String], dedup_enabled: bool) -> Result<Self> {
        let file = File::open(path)?;

        Ok(Self {
            input: BufReader::with_capacity(64 * 1024, file),
            block: Vec::new(),
            next_header: Vec::new(),
            opcode_filter: opcode_filter
                .iter()
                .map(|opcode| opcode.as_bytes().to_vec())
                .collect(),
            dedup_enabled,
            payload_buffer: Vec::new(),
            current_second: None,
            seen_in_second: HashSet::new(),
        })
    }

    // A long WoW header allows a 23-bit payload. Leave room for the text
    // hex dump, line breaks and log headers, even on a corrupt/truncated log.
    fn read_entry(&mut self) -> Result<bool> {
        const MAX_ENTRY: usize = 32 * 1024 * 1024;
        self.block.clear();
        self.block.append(&mut self.next_header);
        loop {
            let at = self.block.len();
            let n = (&mut self.input)
                .take((MAX_ENTRY + 1 - at) as u64)
                .read_until(b'\n', &mut self.block)?;
            ensure!(
                self.block.len() <= MAX_ENTRY,
                "World.log entry exceeds 32 MiB"
            );
            if n == 0 {
                return Ok(at != 0);
            }
            if at > 0 && is_timestamp(&self.block[at..]) {
                self.next_header.extend_from_slice(&self.block[at..]);
                self.block.truncate(at);
                return Ok(true);
            }
        }
    }

    pub fn next_packet(&mut self) -> Result<Option<LogPacket>> {
        while self.read_entry()? {
            let block = &self.block;
            let Some((opcode_name, opcode)) = Self::extract_opcode(block) else {
                continue;
            };
            if !self.opcode_filter.is_empty()
                && !self.opcode_filter.iter().any(|name| name == opcode_name)
            {
                continue;
            }
            if !Self::extract_bytes(block, &mut self.payload_buffer) {
                continue;
            }

            // Some servers send CMSG_MOVE_SET_FLY to clients. Use opcode
            // prefixes only for logs that omit the sender line.
            let outgoing = find(block, b"\nCLIENT:").is_some()
                || (opcode_name.starts_with(b"CMSG_") && find(block, b"\nSERVER:").is_none());
            let timestamp_ms = Self::extract_timestamp(block);
            if self.dedup_enabled
                && let Some(ms) = timestamp_ms
            {
                let second = ms.div_euclid(1000);
                if self.current_second != Some(second) {
                    self.current_second = Some(second);
                    self.seen_in_second.clear();
                }
                let signature = dedup_signature_fnv1a(outgoing, opcode, &self.payload_buffer);
                if !self.seen_in_second.insert(signature) {
                    continue;
                }
            }

            return Ok(Some(LogPacket {
                timestamp_ms,
                opcode,
                outgoing,
                payload: std::mem::take(&mut self.payload_buffer),
            }));
        }
        Ok(None)
    }

    #[inline]
    fn hex_to_bytes(input: &[u8], out: &mut Vec<u8>) -> bool {
        out.clear();

        let mut high_nibble: u8 = 0;
        let mut have_high: bool = false;

        for &byte in input {
            let value = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                b' ' | b'\n' | b'\r' | b'\t' => continue,
                _ => return false,
            };

            if have_high {
                out.push((high_nibble << 4) | value);
                have_high = false;
            } else {
                high_nibble = value;
                have_high = true;
            }
        }

        !have_high
    }

    #[inline]
    fn extract_opcode(block: &[u8]) -> Option<(&[u8], u16)> {
        const PREFIX: &[u8] = b"OPCODE: ";

        let start = find(block, PREFIX)?;
        let rest = &block[start + PREFIX.len()..];

        let open_paren = find(rest, b" (")?;
        let opcode_name = &rest[..open_paren];

        let after_paren = &rest[open_paren + 2..];
        let close_paren = memchr(b')', after_paren)?;

        let hex_part = &after_paren[..close_paren];
        if !hex_part.starts_with(b"0x") {
            return None;
        }

        let hex_digits = std::str::from_utf8(&hex_part[2..]).ok()?;
        let opcode_code = u16::from_str_radix(hex_digits, 16).ok()?;

        Some((opcode_name, opcode_code))
    }

    #[inline]
    fn extract_bytes(block: &[u8], out: &mut Vec<u8>) -> bool {
        const DATA_LF: &[u8] = b"DATA:\n";
        const DATA_CRLF: &[u8] = b"DATA:\r\n";

        if let Some(pos) = find(block, DATA_LF) {
            let payload = &block[pos + DATA_LF.len()..];
            return Self::hex_to_bytes(payload, out);
        }

        if let Some(pos) = find(block, DATA_CRLF) {
            let payload = &block[pos + DATA_CRLF.len()..];
            return Self::hex_to_bytes(payload, out);
        }

        false
    }

    #[inline]
    fn extract_timestamp(block: &[u8]) -> Option<i64> {
        let mut start = 0;
        while start < block.len() && matches!(block[start], b'\n' | b'\r') {
            start += 1;
        }

        let trimmed_block = &block[start..];
        let newline_pos = memchr(b'\n', trimmed_block)?;
        let mut ts_bytes = &trimmed_block[..newline_pos];

        while ts_bytes
            .last()
            .is_some_and(|b| *b == b'\r' || *b == b' ' || *b == b'\t')
        {
            ts_bytes = &ts_bytes[..ts_bytes.len() - 1];
        }

        let ts_str = std::str::from_utf8(ts_bytes).ok()?;
        let naive = NaiveDateTime::parse_from_str(ts_str, "%Y-%m-%d %H:%M:%S%.f").ok()?;

        // World.log records local wall time without a zone.
        Some(
            Local
                .from_local_datetime(&naive)
                .earliest()?
                .timestamp_millis(),
        )
    }
}

#[inline]
fn is_timestamp(line: &[u8]) -> bool {
    line.len() >= 19
        && line[0].is_ascii_digit()
        && line[4] == b'-'
        && line[7] == b'-'
        && line[10] == b' '
        && line[13] == b':'
        && line[16] == b':'
}

#[inline]
fn dedup_signature_fnv1a(outgoing: bool, opcode_code: u16, payload: &[u8]) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 14695981039346656037;
    const FNV_PRIME: u64 = 1099511628211;

    let mut hash = (FNV_OFFSET_BASIS ^ u64::from(outgoing)).wrapping_mul(FNV_PRIME);

    for byte in opcode_code.to_le_bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }

    for &byte in payload {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }

    hash
}
