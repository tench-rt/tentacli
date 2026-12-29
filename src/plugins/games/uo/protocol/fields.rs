//! Variable layouts share their field order between the packet inspector and
//! the encoder. Offsets always refer to the uncompressed packet body.
use anyhow::{Context, Result, ensure};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::mem;
use std::ops::Range;

use crate::client::MetadataValue;
use crate::client::packet::PacketMetadata;

#[derive(Clone, Copy)]
pub(in super::super) enum Text {
    Utf8,
    Big,
    Little,
}

impl Text {
    fn width(self) -> usize {
        match self {
            Self::Utf8 => 1,
            _ => 2,
        }
    }

    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Big => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Self::Little => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Result<String> {
        if matches!(self, Self::Utf8) {
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            return Ok(String::from_utf8_lossy(&bytes[..end]).into_owned());
        }
        let (pairs, remainder) = bytes.as_chunks::<2>();
        ensure!(remainder.is_empty(), "Odd UTF-16 byte count");
        let units = pairs
            .iter()
            .map(|&pair| {
                if matches!(self, Self::Little) {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .take_while(|&unit| unit != 0);
        Ok(char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect())
    }
}

type Object = Map<String, Value>;
type Inspection = (String, Vec<Range<usize>>, Vec<u8>);

#[derive(Default)]
pub(in super::super) struct Fields<'a> {
    input: Option<&'a [u8]>,
    output: Vec<u8>,
    pos: usize,
    values: Object,
    path: String,
    offsets: HashMap<String, MetadataValue>,
    bit_ranges: HashMap<String, Range<usize>>,
    secrets: Vec<Range<usize>>,
}

macro_rules! number {
    ($method:ident, $ty:ty, $read:ident, $write:ident) => {
        pub fn $method(&mut self, key: &str) -> Result<$ty> {
            if self.reading() {
                let offset = self.pos;
                let data = self.take(size_of::<$ty>())?;
                let value = <$ty>::$read(data.try_into()?);
                self.record(key, offset, value);
                Ok(value)
            } else {
                let value: $ty = self.value(key)?;
                self.push(&value.$write())?;
                Ok(value)
            }
        }
    };
}

impl<'a> Fields<'a> {
    pub fn reader(input: &'a [u8]) -> Self {
        Self {
            input: Some(input),
            ..Default::default()
        }
    }

    pub fn writer(values: Value) -> Result<Self> {
        let Value::Object(values) = values else {
            anyhow::bail!("Expected packet fields")
        };
        Ok(Self {
            values,
            ..Default::default()
        })
    }

    pub fn reading(&self) -> bool {
        self.input.is_some()
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn rest(&self) -> &'a [u8] {
        // After an embedded zlib block, output holds the expanded prefix
        // and input starts at the next header. pos stays in HEX coordinates.
        match self.input {
            Some(input) => &input[self.pos - self.output.len()..],
            None => &[],
        }
    }

    pub fn expand(
        &mut self,
        len: usize,
        decode: impl FnOnce(&[u8]) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let input = self.input.context("Expected a compressed UO block")?;
        let header = &input[..self.pos - self.output.len()];
        let bytes = decode(self.take(len)?)?;
        self.input = Some(self.rest());
        self.output.extend_from_slice(header);
        self.output.extend_from_slice(&bytes);
        self.pos = self.output.len();
        Ok(bytes)
    }

    pub fn has(&self, key: &str) -> bool {
        if self.reading() {
            !self.rest().is_empty()
        } else {
            self.values.contains_key(key)
        }
    }

    pub fn value<T: DeserializeOwned>(&mut self, key: &str) -> Result<T> {
        let value = self
            .values
            .remove(key)
            .with_context(|| format!("Missing {}{key}", self.path))?;
        serde_json::from_value(value).with_context(|| format!("Invalid {}{key}", self.path))
    }

    pub fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let start = self.pos;
        let bytes = self
            .rest()
            .get(..len)
            .with_context(|| format!("Truncated UO field at offset {start} ({len} bytes)"))?;
        self.pos += len;
        Ok(bytes)
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<()> {
        ensure!(
            self.output.len() + bytes.len() <= u16::MAX as usize,
            "UO packet too large"
        );
        self.output.extend_from_slice(bytes);
        Ok(())
    }

    pub fn span(&mut self, key: &str, offset: usize, size: usize) {
        self.offsets.insert(
            format!("{}{key}", self.path),
            MetadataValue { offset, size },
        );
    }

    // Bit zero is the high bit of the first byte of a UO network field.
    pub fn bits(&mut self, key: &str, offset: usize, bits: Range<usize>) {
        let path = format!("{}{key}", self.path);
        let range = offset * 8 + bits.start..offset * 8 + bits.end;
        self.offsets
            .insert(path.clone(), MetadataValue::from_bits(&range));
        self.bit_ranges.insert(path, range);
    }

    pub fn record(&mut self, key: &str, offset: usize, value: impl Into<Value>) {
        self.span(key, offset, self.pos - offset);
        self.values.insert(key.to_owned(), value.into());
    }

    pub fn derived(&mut self, key: &str, value: impl Into<Value>) {
        self.values.insert(key.to_owned(), value.into());
    }

    /// Decoded bits and symbolic names highlight the original field in HEX.
    pub fn derived_from(&mut self, key: &str, source: &str, value: impl Into<Value>) {
        let source = format!("{}{source}", self.path);
        if let Some(span) = self.offsets.get(&source).cloned() {
            let path = format!("{}{key}", self.path);
            if let Some(bits) = self.bit_ranges.get(&source).cloned() {
                self.bit_ranges.insert(path.clone(), bits);
            }
            self.offsets.insert(path, span);
        }
        self.derived(key, value);
    }

    pub fn annotation(&mut self, key: &str, source: &str, value: impl Into<Value>) {
        if self.reading() {
            self.derived_from(key, source, value);
        } else {
            self.values.remove(key);
        }
    }

    pub fn label(&mut self, source: &str, name: &str) {
        self.annotation(&format!("{source}_name"), source, name);
    }

    pub fn font(&mut self, key: &str, opcode: u8) -> Result<()> {
        let id = self.u16(key)?;
        if let Some(name) = crate::plugins::games::uo::inspection::labels::font(opcode, id) {
            self.label(key, &name);
        }
        Ok(())
    }

    pub fn named_byte(&mut self, source: &str, names: &[&str]) -> Result<u8> {
        let value = self.u8(source)?;
        if let Some(name) = names.get(value as usize) {
            self.label(source, name);
        }
        Ok(value)
    }

    // Padding occupies space on the wire but has no navigable JSON field.
    pub fn skip(&mut self, key: &str, len: usize) -> Result<()> {
        if self.reading() {
            self.take(len)?;
        } else if self.values.contains_key(key) {
            // Accept older callers that provided the original padding.
            if let Some(n) = self.values[key].as_u64()
                && len == 2
            {
                self.values.remove(key);
                self.push(&u16::try_from(n)?.to_be_bytes())?;
            } else {
                self.bytes(key, len)?;
            }
        } else {
            self.push(&vec![0; len])?;
        }
        Ok(())
    }

    // Some reserved blocks carry non-zero data on specific protocol versions.
    // Keep these round-trippable while omitting long arrays of filler bytes.
    pub fn reserved(&mut self, key: &str, len: usize) -> Result<()> {
        if self.reading()
            && self
                .rest()
                .get(..len)
                .is_some_and(|b| b.iter().any(|&v| v != 0))
        {
            self.bytes(key, len)
        } else {
            self.skip(key, len)
        }
    }

    // Keep earlier JSON input accepted by the public packet builder.
    pub fn alias(&mut self, key: &str, old: &str) {
        if !self.reading()
            && !self.has(key)
            && let Some(value) = self.values.remove(old)
        {
            self.values.insert(key.to_owned(), value);
        }
    }

    pub fn marker(&mut self, key: &str, width: usize) -> Result<()> {
        self.alias(key, "format");
        match width {
            1 => {
                self.u8(key)?;
            }
            2 => {
                self.u16(key)?;
            }
            4 => {
                self.u32(key)?;
            }
            _ => anyhow::bail!("Invalid {key} marker width"),
        }
        Ok(())
    }

    pub fn ipv4(&mut self, key: &str) -> Result<()> {
        use std::net::Ipv4Addr;
        if !self.reading() && self.values.get(key).is_some_and(Value::is_string) {
            let address: Ipv4Addr = self.value(key)?;
            self.push(&address.octets())?;
        } else {
            let value = self.u32(key)?;
            if self.reading() {
                self.values[key] = Ipv4Addr::from(value).to_string().into();
            }
        }
        Ok(())
    }

    pub fn hue(&mut self, key: &str) -> Result<()> {
        use crate::plugins::games::uo::inspection::Catalog;
        let code = self.u16(key)?;
        self.annotation(&format!("{key}_name"), key, Catalog::default().hue(code));
        Ok(())
    }

    pub fn client_mask(&mut self, key: &str) -> Result<()> {
        self.mask(key, 4, crate::plugins::games::uo::inspection::masks::CLIENT)
    }

    pub fn mask(
        &mut self,
        key: &str,
        bytes: usize,
        bits: crate::plugins::games::uo::inspection::masks::Bits,
    ) -> Result<()> {
        use crate::plugins::games::uo::inspection::masks;
        if let Some(label) = self.values.get(key).and_then(Value::as_str) {
            let hex = label
                .strip_prefix("0x")
                .and_then(|s| s.split_once(':'))
                .with_context(|| format!("Invalid {key} mask"))?
                .0;
            let number = u64::from_str_radix(hex, 16)?;
            ensure!(
                label == masks::format(number, bytes, bits),
                "Inconsistent {key} mask"
            );
            self.values[key] = number.into();
        }
        let value = match bytes {
            1 => u64::from(self.u8(key)?),
            4 => u64::from(self.u32(key)?),
            8 => self.u64(key)?,
            _ => anyhow::bail!("Invalid {key} mask width"),
        };
        if self.reading() {
            self.values[key] = masks::format(value, bytes, bits).into();
        }
        Ok(())
    }

    pub fn direction(&mut self, key: &str) -> Result<()> {
        use crate::plugins::games::uo::inspection::labels::DIRECTIONS;
        if !self.reading()
            && let Some(label) = self.values.get(key).and_then(Value::as_str)
        {
            let direction = DIRECTIONS
                .iter()
                .position(|&s| s == label)
                .context("Invalid compass direction")? as u8;
            let running = self
                .values
                .get("running")
                .and_then(Value::as_bool)
                .unwrap_or_default();
            self.values[key] = (direction | if running { 0x80 } else { 0 }).into();
        }
        let code = self.u8(key)?;
        self.annotation("running", key, code & 0x80 != 0);
        if self.reading() {
            if code & 0x78 == 0 {
                self.values[key] = DIRECTIONS[(code & 7) as usize].into();
                self.bits(key, self.pos - 1, 5..8);
            }
            self.bits("running", self.pos - 1, 0..1);
        }
        Ok(())
    }

    pub fn boolean(&mut self, key: &str) -> Result<u8> {
        self.bool_field(key, 1)
    }

    pub fn bool_field(&mut self, key: &str, bytes: usize) -> Result<u8> {
        if let Some(b) = self.values.get(key).and_then(Value::as_bool) {
            self.values[key] = u8::from(b).into();
        }
        let raw = match bytes {
            1 => u32::from(self.u8(key)?),
            2 => u32::from(self.u16(key)?),
            4 => self.u32(key)?,
            _ => anyhow::bail!("Invalid {key} boolean width"),
        };
        // Preserve noncanonical values, including custom shard extensions.
        if self.reading() && raw <= 1 {
            self.values[key] = (raw == 1).into();
        }
        Ok(u8::from(raw != 0))
    }

    pub fn serial(&mut self, key: &str) -> Result<()> {
        let id = self.u32(key)?;
        self.annotation(&format!("{key}_hex"), key, format!("0x{id:08X}"));
        Ok(())
    }

    fn finish_writing(&self) -> Result<()> {
        if let Some(key) = self.values.keys().next() {
            anyhow::bail!("Unexpected field {}{key}", self.path);
        }
        Ok(())
    }

    pub fn into_bytes(self) -> Result<Vec<u8>> {
        self.finish_writing()?;
        Ok(self.output)
    }

    pub fn finish(mut self, metadata: &mut PacketMetadata) -> Result<Inspection> {
        if !self.rest().is_empty() {
            self.tail("trailing")?;
        }
        if !self.output.is_empty() {
            self.output
                .extend_from_slice(self.input.unwrap_or_default());
        }
        let json = serde_json::to_string(&self.values)?;
        metadata.offsets_info = self.offsets;
        metadata.bit_ranges = self.bit_ranges;
        metadata.msb_first = !metadata.bit_ranges.is_empty();
        Ok((json, self.secrets, self.output))
    }

    pub fn secret(&mut self, key: &str, len: usize) -> Result<()> {
        ensure!(self.reading(), "Use the UO login builders for credentials");
        let start = self.pos;
        self.take(len)?;
        self.secrets.push(start..self.pos);
        self.record(key, start, "<redacted>");
        Ok(())
    }

    number!(u8, u8, from_be_bytes, to_be_bytes);
    number!(i8, i8, from_be_bytes, to_be_bytes);
    number!(u16, u16, from_be_bytes, to_be_bytes);
    number!(i16, i16, from_be_bytes, to_be_bytes);
    number!(u32, u32, from_be_bytes, to_be_bytes);
    number!(i32, i32, from_be_bytes, to_be_bytes);
    number!(u64, u64, from_be_bytes, to_be_bytes);
    number!(le16, u16, from_le_bytes, to_le_bytes);

    pub fn bytes(&mut self, key: &str, size: usize) -> Result<()> {
        if self.reading() {
            let offset = self.pos;
            let data = self.take(size)?;
            self.record(key, offset, data.to_vec());
        } else {
            let data: Vec<u8> = self.value(key)?;
            ensure!(data.len() == size, "Expected {size} bytes for {key}");
            self.push(&data)?;
        }
        Ok(())
    }

    pub fn tail(&mut self, key: &str) -> Result<()> {
        if self.reading() {
            self.bytes(key, self.rest().len())
        } else {
            let data: Vec<u8> = self.value(key)?;
            self.push(&data)
        }
    }

    pub fn text(&mut self, key: &str, len: usize, encoding: Text) -> Result<()> {
        if self.reading() {
            let offset = self.pos;
            let value = encoding.decode(self.take(len)?)?;
            self.record(key, offset, value);
        } else {
            let value: String = self.value(key)?;
            let mut data = encoding.encode(&value);
            ensure!(
                data.len() <= len && len <= u16::MAX as usize,
                "Invalid width for {key}"
            );
            data.resize(len, 0);
            self.push(&data)?;
        }
        Ok(())
    }

    pub fn fixed(&mut self, key: &str, len: usize) -> Result<()> {
        self.text(key, len, Text::Utf8)
    }

    pub fn terminated(&mut self, key: &str, encoding: Text) -> Result<()> {
        let width = encoding.width();
        if self.reading() {
            let count = self
                .rest()
                .chunks_exact(width)
                .position(|unit| unit.iter().all(|byte| *byte == 0))
                .with_context(|| format!("Unterminated UO string {key}"))?;
            self.text(key, (count + 1) * width, encoding)
        } else {
            let value: String = self.value(key)?;
            ensure!(!value.contains('\0'), "Embedded terminator in {key}");
            self.push(&encoding.encode(&value))?;
            self.push(&[0; 2][..width])
        }
    }

    pub fn remainder_text(&mut self, key: &str, encoding: Text) -> Result<()> {
        // Some client builds terminate the final string while others rely on
        // the frame length. Keep that distinction when replaying a layout.
        let flag = format!("{key}_terminated");
        let suffix = &[0; 2][..encoding.width()];
        if self.reading() {
            let terminated = self.rest().ends_with(suffix);
            self.text(key, self.rest().len(), encoding)?;
            if terminated {
                self.record(&flag, self.pos - suffix.len(), true);
            }
        } else {
            let value: String = self.value(key)?;
            ensure!(!value.contains('\0'), "Embedded terminator in {key}");
            self.push(&encoding.encode(&value))?;
            if self.has(&flag) && self.value::<bool>(&flag)? {
                self.push(suffix)?;
            }
        }
        Ok(())
    }

    /// The prefix counts code units, including a terminator when required.
    pub fn sized_text(
        &mut self,
        key: &str,
        encoding: Text,
        short: bool,
        terminated: bool,
    ) -> Result<()> {
        let length = format!("{key}_length");
        if !self.reading() {
            let value = self
                .values
                .get(key)
                .and_then(Value::as_str)
                .with_context(|| format!("Missing text {key}"))?;
            ensure!(!value.contains('\0'), "Embedded terminator in {key}");
            let units = encoding.encode(value).len() / encoding.width() + usize::from(terminated);
            let count = self.values.entry(length.clone()).or_insert(units.into());
            ensure!(
                count.as_u64() == Some(units as u64),
                "Invalid length for {key}"
            );
        }
        let count = if short {
            self.u8(&length)? as usize
        } else {
            self.u16(&length)? as usize
        };
        let bytes = count * encoding.width();
        if self.reading() && terminated {
            ensure!(
                count > 0
                    && self
                        .rest()
                        .get(..bytes)
                        .is_some_and(|s| s.ends_with(&[0; 2][..encoding.width()])),
                "Missing terminator for {key}"
            );
        }
        self.text(key, bytes, encoding)
    }

    pub fn text8(&mut self, key: &str) -> Result<()> {
        self.sized_text(key, Text::Utf8, true, false)
    }

    pub fn text16(&mut self, key: &str) -> Result<()> {
        self.sized_text(key, Text::Utf8, false, false)
    }

    pub fn unicode16(&mut self, key: &str) -> Result<()> {
        self.sized_text(key, Text::Big, false, false)
    }

    pub fn count(&mut self, key: &str, width: usize, items: &str) -> Result<usize> {
        if !self.reading() {
            let len = self
                .values
                .get(items)
                .and_then(Value::as_array)
                .with_context(|| format!("Missing list {items}"))?
                .len();
            self.values.entry(key.to_string()).or_insert(len.into());
        }
        match width {
            1 => Ok(self.u8(key)? as usize),
            2 => Ok(self.u16(key)? as usize),
            4 => Ok(self.u32(key)? as usize),
            _ => anyhow::bail!("Invalid UO count width"),
        }
    }

    pub fn list(
        &mut self,
        key: &str,
        count: usize,
        mut field: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let reading = self.reading();
        let mut items = if reading {
            // Validate before allocating. Every entry consumes at least one byte.
            ensure!(count <= self.rest().len(), "Invalid {key} count {count}");
            Vec::new()
        } else {
            let items: Vec<Value> = self.value(key)?;
            ensure!(items.len() == count, "Invalid {key} count");
            items
        };
        let parent = mem::take(&mut self.values);
        let prefix = self.path.len();
        for index in 0..count {
            self.path.push_str(&format!("{key}/{index}/"));
            if !reading {
                let Value::Object(values) = items[index].take() else {
                    anyhow::bail!("Invalid entry at {}", self.path);
                };
                self.values = values;
            }
            field(self)?;
            if reading {
                items.push(Value::Object(mem::take(&mut self.values)));
            } else {
                self.finish_writing()?;
            }
            self.path.truncate(prefix);
        }
        self.values = parent;
        if reading {
            self.derived(key, items);
        }
        Ok(())
    }

    pub fn records(
        &mut self,
        key: &str,
        size: usize,
        field: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let count = if self.reading() {
            ensure!(
                self.rest().len().is_multiple_of(size),
                "Partial entry in {key}"
            );
            self.rest().len() / size
        } else {
            self.values
                .get(key)
                .and_then(Value::as_array)
                .with_context(|| format!("Missing list {key}"))?
                .len()
        };
        self.list(key, count, field)
    }

    /// A zero ID ends the list. A width of zero means records fill the frame.
    pub fn until_zero(
        &mut self,
        key: &str,
        width: usize,
        mut field: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let parent = mem::take(&mut self.values);
        let prefix = self.path.len();
        let mut items = Vec::new();
        loop {
            if width == 0 && self.rest().is_empty() {
                break;
            }
            let id = self
                .rest()
                .get(..width)
                .context("Missing list terminator")?;
            if width > 0 && id.iter().all(|&b| b == 0) {
                break;
            }
            self.path.push_str(&format!("{key}/{}/", items.len()));
            let start = self.pos;
            field(self)?;
            ensure!(self.pos > start, "Empty record in {key}");
            items.push(Value::Object(mem::take(&mut self.values)));
            self.path.truncate(prefix);
        }
        self.values = parent;
        self.derived(key, items);
        if width > 0 {
            self.marker("terminator", width)?;
        }
        Ok(())
    }
}
