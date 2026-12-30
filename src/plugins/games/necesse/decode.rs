//! Necesse's PacketReader advances independent byte and flag cursors.
//! Only a nested content packet starts new cursors. Offsets stay relative to
//! the outer message body, including when a flag lives before other fields.
use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Cursor;
use std::ops::Range;

use crate::client::prelude::*;

pub(super) struct Decoder<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
    next_bit: Option<usize>,
    path: String,
    fields: Map<String, Value>,
    spans: HashMap<String, Range<usize>>,
    private: Vec<Range<usize>>,
}

macro_rules! number {
    ($kind:ident) => {
        pub fn $kind(&mut self, key: &str) -> Result<$kind> {
            let start = self.pos;
            let bytes = self.take(size_of::<$kind>())?;
            let value = $kind::from_be_bytes(bytes.try_into().unwrap());
            self.set(key, value);
            self.span(key, start);
            Ok(value)
        }
    };
}

impl<'a> Decoder<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            end: data.len(),
            next_bit: None,
            path: String::new(),
            fields: Map::new(),
            spans: HashMap::new(),
            private: Vec::new(),
        }
    }

    pub fn left(&self) -> usize {
        self.end - self.pos
    }

    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        ensure!(
            size <= self.left(),
            "Short Necesse field at byte {}",
            self.pos
        );
        let start = self.pos;
        self.pos += size;
        Ok(&self.data[start..self.pos])
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.fields.insert(key.into(), value.into());
    }

    fn span(&mut self, key: &str, start: usize) {
        if self.pos > start {
            self.spans
                .insert(format!("{}{key}", self.path), start * 8..self.pos * 8);
        }
    }

    // Desktop authentication is an account identifier, also used to
    // reconnect. Keep the eight bytes in place for field navigation.
    pub fn private_id(&mut self, key: &str) -> Result<()> {
        let start = self.pos;
        self.take(8)?;
        self.private.push(start..self.pos);
        self.set(key, 0);
        self.span(key, start);
        Ok(())
    }

    number!(u8);
    number!(i8);
    number!(u16);
    number!(i16);
    number!(u32);
    number!(i32);
    number!(i64);
    number!(u64);
    number!(f32);
    number!(f64);

    // ByteIterator.getNextBit reserves a flag byte on first use, then keeps
    // using it LSB first even across intervening integers and strings.
    fn bit(&mut self) -> Result<(usize, bool)> {
        let bit = if let Some(bit) = self.next_bit {
            bit
        } else {
            self.take(1)?;
            (self.pos - 1) * 8
        };
        self.next_bit = (bit % 8 != 7).then_some(bit + 1);
        Ok((bit, self.data[bit / 8] & (1 << (bit % 8)) != 0))
    }

    pub fn flag(&mut self, key: &str) -> Result<bool> {
        let (bit, value) = self.bit()?;
        self.spans
            .insert(format!("{}{key}", self.path), bit..bit + 1);
        self.set(key, value);
        Ok(value)
    }

    pub fn bits(&mut self, key: &str, count: u8) -> Result<u8> {
        let mut value = 0;
        let mut first = None;
        for i in 0..count {
            let (bit, set) = self.bit()?;
            first.get_or_insert(bit);
            value |= u8::from(set) << i;
            // Do not attribute intervening bytes to a split bit field.
            if first == Some(bit - i as usize) {
                self.spans
                    .insert(format!("{}{key}", self.path), bit - i as usize..bit + 1);
            }
        }
        self.set(key, value);
        Ok(value)
    }

    pub fn registry(&mut self, key: &str, names: &[&str]) -> Result<u16> {
        let id = self.u16(&format!("{key}_id"))?;
        if let Some(name) = names.get(id as usize) {
            self.set(key, *name);
        }
        Ok(id)
    }

    pub fn string(&mut self, key: &str) -> Result<String> {
        self.utf16(key, false)
    }

    pub fn utf16(&mut self, key: &str, long: bool) -> Result<String> {
        // Packet.putString writes Java chars (UTF-16BE), not UTF-8 bytes.
        let start = self.pos;
        let n = if long {
            u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize
        } else {
            u16::from_be_bytes(self.take(2)?.try_into().unwrap()) as usize
        };
        ensure!(n <= self.left() / 2, "Truncated Necesse string");
        let bytes = self.take(n * 2)?;
        let text = char::decode_utf16(
            bytes
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]])),
        )
        .collect::<Result<String, _>>()
        .context("Invalid Necesse UTF-16")?;
        self.set(key, text.clone());
        self.span(key, start);
        Ok(text)
    }

    pub fn record<T>(&mut self, key: &str) -> Result<T>
    where
        T: for<'b> BinRead<Args<'b> = ()> + CalculateMetadata + Serialize,
    {
        let start = self.pos;
        let mut cursor = Cursor::new(&self.data[start..self.end]);
        let value = T::read_be(&mut cursor)?;
        self.pos += cursor.position() as usize;
        let mut ctx = MetadataContext::default();
        value.calculate(&mut ctx);
        for (field, meta) in ctx.metadata {
            let at = start + meta.offset;
            self.spans.insert(
                format!("{}{key}/{field}", self.path),
                at * 8..(at + meta.size) * 8,
            );
        }
        self.set(key, serde_json::to_value(&value)?);
        self.span(key, start);
        Ok(value)
    }

    fn at(&mut self, key: &str, read: impl FnOnce(&mut Self) -> Result<()>) -> Result<Value> {
        let start = self.pos;
        let parent = std::mem::take(&mut self.fields);
        let len = self.path.len();
        self.path.push_str(key);
        self.path.push('/');
        read(self)?;
        self.path.truncate(len);
        self.span(key, start);
        Ok(Value::Object(std::mem::replace(&mut self.fields, parent)))
    }

    pub fn group(&mut self, key: &str, read: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let value = self.at(key, read)?;
        self.set(key, value);
        Ok(())
    }

    // Extension types can be registered independently by the game. If an
    // inline value has no known size, leave the entire extension in HEX
    // instead of advancing the reader past a guessed boundary.
    pub fn extension(&mut self, read: impl FnOnce(&mut Self) -> Result<()>) {
        let mut tail = Self::new(self.data);
        tail.pos = self.pos;
        tail.end = self.end;
        tail.next_bit = self.next_bit;
        tail.path = self.path.clone();
        if read(&mut tail).is_ok() {
            self.pos = tail.pos;
            self.next_bit = tail.next_bit;
            self.fields.extend(tail.fields);
            self.spans.extend(tail.spans);
        }
        // An unknown later field cannot undo identification of a
        // private field in the validated prefix of the extension.
        self.private.extend(tail.private);
    }

    pub fn list(
        &mut self,
        key: &str,
        count: usize,
        mut read: impl FnMut(&mut Self, usize) -> Result<()>,
    ) -> Result<()> {
        // Local per-array limit. No collection count can reserve unbounded
        // space before its elements have been read.
        ensure!(count <= 4096, "Too many Necesse entries in {key}");
        let start = self.pos;
        let mut entries = Vec::new();
        for i in 0..count {
            entries.push(self.at(&format!("{key}/{i}"), |d| read(d, i))?);
        }
        self.set(key, entries);
        self.span(key, start);
        Ok(())
    }

    // Dense region layers use an implicit row-major cell index. Keep a span
    // for each value so JSON navigation can highlight a single tile.
    pub fn values(
        &mut self,
        key: &str,
        n: usize,
        mut read: impl FnMut(&mut Self, &str) -> Result<()>,
    ) -> Result<()> {
        ensure!(n <= 4096, "Too many Necesse values in {key}");
        let start = self.pos;
        let mut values = Vec::new();
        for i in 0..n {
            let field = format!("{key}/{i}");
            read(self, &field)?;
            values.push(self.fields.remove(&field).context("Missing layer value")?);
        }
        self.span(key, start);
        self.set(key, values);
        Ok(())
    }

    pub fn sparse(
        &mut self,
        key: &str,
        n: usize,
        mut read: impl FnMut(&mut Self, usize) -> Result<()>,
    ) -> Result<()> {
        let start = self.pos;
        ensure!(n <= 4096, "Too many Necesse entries in {key}");
        let mut records = Vec::new();
        for i in 0..n {
            if self.bit()?.1 {
                let path = format!("{key}/{}", records.len());
                records.push(self.at(&path, |d| read(d, i))?);
            }
        }
        self.span(key, start);
        self.set(key, records);
        Ok(())
    }

    pub fn opaque(&mut self, key: &str, n: usize) -> Result<()> {
        let start = self.pos;
        self.take(n)?;
        self.set(key, n);
        self.span(key, start);
        Ok(())
    }

    pub fn blob(&mut self, key: &str) -> Result<()> {
        let start = self.pos;
        let n = u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize;
        self.opaque(key, n)?;
        self.span(key, start);
        Ok(())
    }

    pub fn content(&mut self, key: &str, read: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        // PacketWriter.putNextContentPacket prefixes the byte length as int.
        let n = u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize;
        ensure!(n <= self.left(), "Truncated Necesse content packet {key}");
        let end = self.end;
        let bit = self.next_bit.take();
        self.end = self.pos + n;
        self.group(key, |d| {
            read(d)?;
            d.rest()
        })?;
        self.end = end;
        self.next_bit = bit;
        Ok(())
    }

    fn rest(&mut self) -> Result<()> {
        if self.left() > 0 {
            self.opaque("remaining_bytes", self.left())?;
        }
        Ok(())
    }
}

// Capture stores the body before handlers run. Reuse the same decoder on
// the few credential-bearing packet types instead of maintaining another
// copy of the variable-width offsets. Hide IDs even if a later field fails.
pub(super) fn redact(body: &mut [u8], read: impl FnOnce(&mut Decoder<'_>) -> Result<()>) {
    let mut d = Decoder::new(body);
    let _ = read(&mut d);
    for range in d.private {
        body[range].fill(0);
    }
}

pub(super) fn decode(
    packet: &mut Packet,
    read: impl FnOnce(&mut Decoder<'_>) -> Result<()>,
) -> Result<()> {
    let mut d = Decoder::new(&packet.content.body);
    read(&mut d)?;
    d.rest()?;
    let json = serde_json::to_string(&d.fields)?;
    let mut offsets = HashMap::with_capacity(d.spans.len());
    let mut bits = HashMap::new();
    for (field, span) in d.spans {
        offsets.insert(field.clone(), MetadataValue::from_bits(&span));
        if span.start % 8 != 0 || span.end % 8 != 0 {
            bits.insert(field, span);
        }
    }
    packet.set_offset_info(offsets);
    packet.metadata.bit_ranges = bits;
    packet.set_json(json);
    Ok(())
}

// The game-specific parser is synchronous and stateless. The session and
// world processors see the result only once every field has been validated.
macro_rules! handler {
    ($read:expr) => {
        pub(super) struct Handler;

        #[async_trait::async_trait]
        impl $crate::client::packet::PacketHandler for Handler {
            async fn handle(
                &mut self,
                packet: &mut $crate::client::packet::Packet,
                _: $crate::client::SharedContext,
            ) -> anyhow::Result<Vec<$crate::client::types::HandlerOutput>> {
                $crate::plugins::games::necesse::decode::decode(packet, $read)?;
                Ok(Vec::new())
            }
        }
    };
}

pub(super) use handler;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_flags_resume_the_parent_byte_after_a_content_packet() -> Result<()> {
        // Outer bits 0 and 2, inner bit 1. The number sits between outer flags.
        let mut p = Packet::default();
        p.set_body(vec![5, 0, 42, 0, 0, 0, 1, 2]);
        decode(&mut p, |d| {
            assert!(d.flag("a")?);
            assert_eq!(d.u16("value")?, 42);
            d.content("part", |d| {
                assert!(!d.flag("x")?);
                assert!(d.flag("y")?);
                Ok(())
            })?;
            assert_eq!(d.bits("state", 2)?, 2);
            Ok(())
        })?;
        assert_eq!(p.field_bits("part/y"), Some(57..58));
        assert_eq!(p.field_bits("state"), Some(1..3));
        assert_eq!(p.field_bits("value"), Some(8..24));
        Ok(())
    }
}
