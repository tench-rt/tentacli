use anyhow::Result;
use serde_json::Value;
use std::collections::HashMap;
use std::ops::Range;

use super::huffman::Reader;
use crate::client::prelude::*;

// Both engine string limits include the terminating NUL. Configstrings may
// span several reliable commands, each with the smaller single-command limit.
pub(super) const MAX_STRING_CHARS: usize = 1024;
pub(super) const CONFIGSTRING_BYTES: usize = 8192;

#[derive(Default)]
pub struct Offsets {
    pub bytes: HashMap<String, MetadataValue>,
    bits: HashMap<String, Range<usize>>,
}

impl Offsets {
    // Bit-packed fields may share a boundary byte. Keep the exact bits as
    // well as the byte envelope used by the regular hex view.
    pub fn field(&mut self, path: String, base: usize, start: usize, end: usize) {
        let bits = base * 8 + start..base * 8 + end;
        let bytes = MetadataValue::from_bits(&bits);
        if !start.is_multiple_of(8) || !end.is_multiple_of(8) {
            self.bits.insert(path.clone(), bits);
        }
        self.bytes.insert(path, bytes);
    }

    pub fn apply(self, packet: &mut Packet) {
        packet.set_offset_info(self.bytes);
        packet.metadata.bit_ranges = self.bits;
    }
}

// EOF survives decompression. Alignment belongs only to the encoded stream,
// so its bit count is a diagnostic with no range in the displayed body.
pub fn message_end(
    json: &mut Value,
    offsets: &mut Offsets,
    name: &str,
    base: usize,
    eof: Range<usize>,
    remaining: usize,
) {
    json["message_end"] = name.into();
    offsets.field("message_end".into(), base, eof.start, eof.end);
    if remaining != 0 {
        let key = if remaining <= 8 {
            "padding_bits"
        } else {
            "trailing_bits"
        };
        json[key] = remaining.into();
    }
}

pub struct Decoder<'a> {
    pub input: Reader<'a>,
    pub offsets: Offsets,
    prefix: String,
}

impl<'a> Decoder<'a> {
    pub fn new(payload: &'a [u8]) -> Self {
        Self {
            input: Reader::new(payload),
            offsets: Offsets::default(),
            prefix: String::new(),
        }
    }

    pub fn field<T>(&mut self, key: &str, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.field_from(key, self.input.decoded.bit, read)
    }

    // Include the service opcode in the enclosing record, not its first field.
    pub fn field_from<T>(
        &mut self,
        key: &str,
        start: usize,
        read: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.scope(key, |d| {
            let result = read(d)?;
            if d.input.decoded.bit > start {
                // The reassembled server message retains its four-byte sequence.
                d.offsets
                    .field(d.prefix.clone(), 4, start, d.input.decoded.bit);
            }
            Ok(result)
        })
    }

    // Revisit a decoded record to label its fields without consuming more bits.
    pub fn scope<T>(&mut self, key: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = self.prefix.len();
        if old != 0 {
            self.prefix.push('/');
        }
        self.prefix.push_str(key);
        let result = f(self);
        self.prefix.truncate(old);
        result
    }

    pub fn number(&mut self, key: &str, bits: usize) -> Result<u32> {
        self.field(key, |d| d.input.bits(bits))
    }

    pub fn mark(&mut self, key: &str, range: Range<usize>) {
        if !range.is_empty() {
            self.scope(key, |d| {
                d.offsets.field(d.prefix.clone(), 4, range.start, range.end);
            });
        }
    }

    pub fn alias(&mut self, field: &str, name: &str) {
        // A value inherited from a previous snapshot has no bytes in this one.
        let path = format!("{}/{field}", self.prefix);
        if let Some(span) = self.offsets.bytes.get(&path).cloned() {
            let alias = format!("{}/{name}", self.prefix);
            if let Some(bits) = self.offsets.bits.get(&path).cloned() {
                self.offsets.bits.insert(alias.clone(), bits);
            }
            self.offsets.bytes.insert(alias, span);
        }
    }

    pub fn rename(&mut self, field: &str, name: &str) {
        let path = format!("{}/{field}", self.prefix);
        if let Some(span) = self.offsets.bytes.remove(&path) {
            let key = format!("{}/{name}", self.prefix);
            if let Some(bits) = self.offsets.bits.remove(&path) {
                self.offsets.bits.insert(key.clone(), bits);
            }
            self.offsets.bytes.insert(key, span);
        }
    }

    // Each decoded character occupies one byte, even in an unaligned string.
    pub fn substring(&mut self, key: &str, start: usize, range: Range<usize>) {
        self.mark(key, start + range.start * 8..start + range.end * 8);
    }

    // Both SVC_CONFIGSTRING and the "cs" command contain the same info
    // strings. Bind each annotation to its value inside the string.
    pub fn config_fields(&mut self, config: &Value, text: &str, start: usize) {
        for key in ["kind", "client_id", "location_id"] {
            if config.get(key).is_some() {
                self.alias("index", key);
            }
        }
        let fields: &[(&str, &str)] = match config["kind"].as_str() {
            Some("SERVER_INFO") => &[
                ("sv_hostname", "server_name"),
                ("mapname", "map"),
                ("g_gametype", "game_type"),
                ("sv_maxclients", "max_clients"),
                ("fraglimit", "frag_limit"),
                ("timelimit", "time_limit_minutes"),
            ],
            Some("SYSTEM_INFO") => &[("sv_pure", "pure")],
            Some("PLAYER") => &[
                ("n", "name"),
                ("t", "team"),
                ("model", "model"),
                ("skill", "bot_skill"),
                ("skill", "is_bot"),
            ],
            Some("LOCATION") => {
                self.substring("name", start, 0..text.len());
                return;
            }
            _ => return,
        };
        for &(key, field) in fields {
            if config.get(field).is_some()
                && let Some(range) = super::world::info_range(text, key)
            {
                self.substring(field, start, range);
            }
        }
    }

    pub fn string(&mut self, key: &str, limit: usize) -> Result<String> {
        self.field(key, |d| d.input.string(limit))
    }

    pub fn bytes(&mut self, key: &str, len: usize) -> Result<Vec<u8>> {
        self.field(key, |d| {
            (0..len)
                .map(|index| d.field(&index.to_string(), |d| d.input.byte()))
                .collect()
        })
    }
}
