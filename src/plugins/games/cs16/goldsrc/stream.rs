use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::ops::Range;

use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::client::prelude::{
    CalculateMetadata, ExtractMetadata, MetadataContext, MetadataValue, Packet,
};

// Legacy servers may send names in a local code page. A replacement character
// in the inspector must not shift the offsets of the fields that follow it.
#[derive(Clone)]
pub struct Text(Vec<u8>);

impl Text {
    pub fn string(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&String::from_utf8_lossy(&self.0))
    }
}

impl BinRead for Text {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: binrw::Endian,
        _: (),
    ) -> binrw::BinResult<Self> {
        Ok(Self(binrw::NullString::read_options(reader, endian, ())?.0))
    }
}

impl CalculateMetadata for Text {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let size = self.0.len() + 1;
        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                offset: ctx.offset,
                size,
            },
        );
        ctx.offset += size;
        ctx
    }
}

// GoldSrc writes packed fields least-significant bit first. The last
// byte of a client command is padded with zeroes to a byte boundary.
#[derive(Default)]
pub struct BitWriter {
    pub bytes: Vec<u8>,
    pub bit: usize,
}

impl BitWriter {
    pub fn write(&mut self, value: u32, width: usize) {
        debug_assert!(width <= 32);
        for i in 0..width {
            if self.bit.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.bit / 8] |= (((value >> i) & 1) as u8) << (self.bit % 8);
            self.bit += 1;
        }
    }
}

// One LSB-first cursor for the entire command stream. Engine commands have
// no length prefix. A game DLL registration supplies a strict byte limit.
pub struct Stream {
    pub bytes: Vec<u8>,
    pub bit: usize,
    pub end: usize,
    pub prefix: String,
    pub skipped: usize,
    offsets: HashMap<String, MetadataValue>,
    bits: HashMap<String, Range<usize>>,
}

impl Stream {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bit: 0,
            end: bytes.len() * 8,
            bytes,
            prefix: String::new(),
            skipped: 0,
            offsets: HashMap::new(),
            bits: HashMap::new(),
        }
    }

    pub fn apply(self, packet: &mut Packet) {
        packet.set_offset_info(self.offsets);
        packet.metadata.bit_ranges = self.bits;
    }

    // A failed command is displayed as a single raw range. Remove
    // provisional field offsets that no longer have JSON counterparts.
    pub fn rewind_command(&mut self, start: usize) {
        let prefix = format!("{}/", self.prefix);
        self.offsets.retain(|key, _| !key.starts_with(&prefix));
        self.bits.retain(|key, _| !key.starts_with(&prefix));
        self.bit = start * 8;
    }

    fn key(&self, field: &str) -> String {
        if self.prefix.is_empty() {
            field.into()
        } else {
            format!("{}/{field}", self.prefix)
        }
    }

    pub fn mark(&mut self, field: &str, start: usize) {
        if self.bit <= start {
            return;
        }
        // The displayed body concatenates command bodies without the opcodes
        // and variable-length prefixes used to dispatch them.
        let range = start - self.skipped * 8..self.bit - self.skipped * 8;
        let key = self.key(field);
        let offset = range.start / 8;
        self.offsets.insert(
            key.clone(),
            MetadataValue {
                offset,
                size: range.end.div_ceil(8) - offset,
            },
        );
        if range.start % 8 != 0 || range.end % 8 != 0 {
            self.bits.insert(key, range);
        }
    }

    pub fn read<T>(&mut self) -> Result<T>
    where
        T: BinRead + ExtractMetadata,
        for<'a> T: BinRead<Args<'a> = ()>,
    {
        ensure!(self.bit.is_multiple_of(8), "Unaligned GoldSrc structure");
        let start = self.bit / 8;
        let mut reader = Cursor::new(&self.bytes[start..self.end / 8]);
        let value = T::read_le(&mut reader)?;
        self.bit += reader.position() as usize * 8;
        for (field, mut range) in value.extract_metadata() {
            range.offset += start - self.skipped;
            self.offsets.insert(self.key(&field), range);
        }
        Ok(value)
    }

    pub fn value<T>(&mut self) -> Result<Value>
    where
        T: BinRead + ExtractMetadata + Serialize,
        for<'a> T: BinRead<Args<'a> = ()>,
    {
        Ok(serde_json::to_value(self.read::<T>()?)?)
    }

    pub fn peek(&self, width: usize) -> Result<u32> {
        ensure!(
            width <= 32 && self.bit + width <= self.end,
            "Truncated GoldSrc field at bit {} (+{width})",
            self.bit
        );
        let mut word = 0u64;
        for (index, &b) in self.bytes[self.bit / 8..(self.bit + width).div_ceil(8)]
            .iter()
            .enumerate()
        {
            word |= u64::from(b) << (8 * index);
        }
        Ok(((word >> (self.bit % 8)) & ((1u64 << width) - 1)) as u32)
    }

    pub fn take(&mut self, width: usize) -> Result<u32> {
        let value = self.peek(width)?;
        self.bit += width;
        Ok(value)
    }

    pub fn number(&mut self, key: &str, width: usize) -> Result<u32> {
        let start = self.bit;
        let value = self.take(width)?;
        self.mark(key, start);
        Ok(value)
    }

    // BitBuffer::ReadSBits uses sign-magnitude, with the sign bit first.
    pub fn signed(&mut self, width: usize) -> Result<i32> {
        ensure!((1..=32).contains(&width), "Invalid signed field width");
        let negative = self.take(1)? != 0;
        let n = self.take(width - 1)? as i32;
        Ok(if negative { -n } else { n })
    }

    pub fn string(&mut self, key: &str) -> Result<String> {
        let start = self.bit;
        let mut data = Vec::new();
        loop {
            let b = self.take(8)? as u8;
            if b == 0 {
                break;
            }
            data.push(b);
        }
        self.mark(key, start);
        Ok(String::from_utf8_lossy(&data).into_owned())
    }

    pub fn raw(&mut self, key: &str, size: usize) -> Result<Vec<u8>> {
        ensure!(size <= (self.end - self.bit) / 8, "Truncated {key}");
        let start = self.bit;
        let mut data = Vec::with_capacity(size);
        for _ in 0..size {
            data.push(self.take(8)? as u8);
        }
        self.mark(key, start);
        Ok(data)
    }

    pub fn remaining(&self) -> usize {
        (self.end - self.bit) / 8
    }

    pub fn align(&mut self) {
        self.bit = self.bit.next_multiple_of(8);
    }
}
