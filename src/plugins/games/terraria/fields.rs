use std::io::{Cursor, Read, Seek, Write};

use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::Serialize;

use crate::client::prelude::*;

fn invalid(reason: &str) -> binrw::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, reason).into()
}

fn span(ctx: &mut MetadataContext, size: usize) -> &mut MetadataContext {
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

// BinaryReader.Read7BitEncodedInt consumes low groups first. The fifth
// byte has only four data bits left, including the sign bit of Int32.
#[derive(Clone, Copy, Serialize)]
#[serde(transparent)]
pub(super) struct VarInt(pub i32);

impl VarInt {
    fn width(self) -> usize {
        (32 - (self.0 as u32).leading_zeros()).div_ceil(7).max(1) as usize
    }
}

impl BinRead for VarInt {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(reader: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        let mut value = 0u32;
        for shift in (0..32).step_by(7) {
            let b = u8::read_le(reader)?;
            if shift == 28 && b > 15 {
                return Err(invalid("Terraria Int32 overflow"));
            }
            value |= u32::from(b & 0x7f) << shift;
            if b < 128 {
                if shift > 0 && b == 0 {
                    return Err(invalid("Overlong Terraria Int32"));
                }
                return Ok(Self(value as i32));
            }
        }
        Err(invalid("Unterminated Terraria Int32"))
    }
}

impl BinWrite for VarInt {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(&self, writer: &mut W, _: Endian, _: ()) -> BinResult<()> {
        let mut n = self.0 as u32;
        while n >= 128 {
            ((n as u8) | 0x80).write_le(writer)?;
            n >>= 7;
        }
        (n as u8).write_le(writer)
    }
}

impl CalculateMetadata for VarInt {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, self.width())
    }
}

// System.IO.BinaryWriter.Write(string) prefixes the UTF-8 byte count,
// not the number of characters. Include the prefix in the highlighted range.
#[derive(Clone, Serialize)]
#[serde(transparent)]
pub(super) struct Text(pub String);

impl BinRead for Text {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(reader: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        let n = u16::try_from(VarInt::read_le(reader)?.0)
            .map_err(|_| invalid("String exceeds a Terraria frame"))?;
        let mut data = vec![0; usize::from(n)];
        reader.read_exact(&mut data)?;
        Ok(Self(
            String::from_utf8(data).map_err(|_| invalid("Invalid Terraria UTF-8"))?,
        ))
    }
}

impl BinWrite for Text {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(&self, writer: &mut W, _: Endian, _: ()) -> BinResult<()> {
        let n =
            u16::try_from(self.0.len()).map_err(|_| invalid("String exceeds a Terraria frame"))?;
        VarInt(i32::from(n)).write_le(writer)?;
        writer.write_all(self.0.as_bytes())?;
        Ok(())
    }
}

impl CalculateMetadata for Text {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, VarInt(self.0.len() as i32).width() + self.0.len())
    }
}

// NetworkText.Serialize recursively encodes formatting arguments. Preserve
// unknown localization keys so that replay does not depend on a client locale.
#[derive(Serialize, FieldsMetadata)]
pub(super) struct NetworkText {
    pub mode: u8,
    pub text: Text,
    pub count: Option<u8>,
    pub arguments: Vec<NetworkText>,
}

impl NetworkText {
    fn decode<R: Read + Seek>(reader: &mut R, depth: usize) -> BinResult<Self> {
        // Local recursion guard for hostile or corrupt recordings.
        if depth > 16 {
            return Err(invalid("Too many nested Terraria substitutions"));
        }
        let mode = u8::read_le(reader)?;
        let text = Text::read_le(reader)?;
        let count = match mode {
            0 => None,
            1 | 2 => Some(u8::read_le(reader)?),
            _ => return Err(invalid("Invalid NetworkText mode")),
        };
        let mut arguments = Vec::new();
        for _ in 0..count.unwrap_or(0) {
            arguments.push(Self::decode(reader, depth + 1)?);
        }
        Ok(Self {
            mode,
            text,
            count,
            arguments,
        })
    }

    pub fn display(&self) -> String {
        // A short template can repeat a nested argument many times. Limit the
        // total rendered text to one frame and retain the original on overflow.
        let mut budget = usize::from(u16::MAX);
        self.render(&mut budget)
            .unwrap_or_else(|| self.text.0.clone())
    }

    fn render(&self, budget: &mut usize) -> Option<String> {
        if self.arguments.is_empty() {
            *budget = budget.checked_sub(self.text.0.len())?;
            return Some(self.text.0.clone());
        }
        let args = self
            .arguments
            .iter()
            .map(|arg| arg.render(budget))
            .collect::<Option<Vec<_>>>()?;
        let mut out = String::new();
        let mut append = |text: &str| {
            *budget = budget.checked_sub(text.len())?;
            out.push_str(text);
            Some(())
        };
        if self.mode == 2 {
            append(&self.text.0)?;
            append(" (")?;
            append(&args.join(", "))?;
            append(")")?;
            return Some(out);
        }
        // Substitute only in the template. An argument containing "{1}" is
        // literal text and must not be expanded again by the next argument.
        let mut tail = self.text.0.as_str();
        while let Some((before, after)) = tail.split_once('{') {
            append(before)?;
            // The argument count is a byte, so a valid index needs at most
            // three digits. Avoid rescanning the tail for an unmatched brace.
            let n = after.bytes().take(3).take_while(u8::is_ascii_digit).count();
            if let Some(rest) = after[n..].strip_prefix('}')
                && let Ok(i) = after[..n].parse::<usize>()
                && let Some(arg) = args.get(i)
            {
                append(arg)?;
                tail = rest;
            } else {
                append("{")?;
                tail = after;
            }
        }
        append(tail)?;
        Some(out)
    }
}

impl BinRead for NetworkText {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(reader: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        Self::decode(reader, 0)
    }
}

// A frame has one unambiguous end, so read optional trailing components
// from this packet only. Used for records whose layout depends on content IDs.
pub(super) fn remaining(cursor: &Cursor<&[u8]>) -> usize {
    cursor
        .get_ref()
        .len()
        .saturating_sub(cursor.position() as usize)
}

// Composite messages have one cursor. Nested field paths point into the
// displayed body, including all earlier records and any variable-size text.
pub(super) struct Fields<'a> {
    pub input: Cursor<&'a [u8]>,
    pub offsets: std::collections::HashMap<String, MetadataValue>,
}

impl<'a> Fields<'a> {
    pub fn new(body: &'a [u8]) -> Self {
        Self {
            input: Cursor::new(body),
            offsets: Default::default(),
        }
    }

    pub fn pos(&self) -> usize {
        self.input.position() as usize
    }

    pub fn remaining(&self) -> usize {
        remaining(&self.input)
    }

    pub fn span(&mut self, key: &str, start: usize) {
        self.offsets.insert(
            key.to_owned(),
            MetadataValue {
                offset: start,
                size: self.pos() - start,
            },
        );
    }

    pub fn field<T>(&mut self, key: &str) -> anyhow::Result<T>
    where
        T: BinRead,
        for<'b> T::Args<'b>: Default,
    {
        let start = self.pos();
        let value = T::read_le(&mut self.input)?;
        self.span(key, start);
        Ok(value)
    }

    pub fn record<T>(&mut self, prefix: &str) -> anyhow::Result<T>
    where
        T: BinRead + ExtractMetadata,
        for<'b> T::Args<'b>: Default,
    {
        let start = self.pos();
        let record = T::read_le(&mut self.input)?;
        for (key, mut range) in record.extract_metadata() {
            range.offset += start;
            self.offsets.insert(format!("{prefix}{key}"), range);
        }
        Ok(record)
    }

    pub fn finish(self) -> anyhow::Result<std::collections::HashMap<String, MetadataValue>> {
        anyhow::ensure!(
            self.remaining() == 0,
            "{} trailing bytes at {}",
            self.remaining(),
            self.pos()
        );
        Ok(self.offsets)
    }
}

// XNA HalfVector2 stores X in the low word. Use the wire width for
// metadata even though each coordinate is presented as an f32.
#[derive(BinRead, FieldsMetadata)]
#[br(little)]
pub(super) struct Half(pub u16);

impl Half {
    pub fn value(&self) -> f32 {
        half::f16::from_bits(self.0).to_f32()
    }
}

impl Serialize for Half {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f32(self.value())
    }
}
