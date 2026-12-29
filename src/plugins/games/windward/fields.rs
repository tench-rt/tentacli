use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::Serialize;
use std::io::{Read, Seek, Write};

use crate::client::prelude::*;

pub(super) fn invalid(reason: &str) -> binrw::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, reason).into()
}

pub(super) fn span(ctx: &mut MetadataContext, size: usize) -> &mut MetadataContext {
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

// BinaryWriter.Write(string) counts UTF-8 bytes in 7-bit groups. TNet's
// WriteInt below is a different prefix, even for strings inside an array.
#[derive(Clone, Debug, Serialize)]
#[serde(transparent)]
pub(super) struct Text(pub String);

impl Text {
    fn length(&self) -> usize {
        let n = self.0.len();
        (usize::BITS - n.leading_zeros()).div_ceil(7).max(1) as usize
    }
}

impl BinRead for Text {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(r: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        let mut len = 0usize;
        for shift in (0..=21).step_by(7) {
            let b = u8::read_le(r)?;
            len |= usize::from(b & 0x7f) << shift;
            if b < 128 {
                if shift > 0 && b == 0 || len > 1 << 24 {
                    return Err(invalid("Invalid TNet string length"));
                }
                // A short packet cannot force an allocation for the declared length.
                let mut text = String::new();
                if r.take(len as u64).read_to_string(&mut text)? != len {
                    return Err(invalid("Truncated TNet string"));
                }
                return Ok(Self(text));
            }
        }
        Err(invalid("String exceeds a TNet packet"))
    }
}

impl BinWrite for Text {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(&self, w: &mut W, _: Endian, _: ()) -> BinResult<()> {
        let mut len = self.0.len();
        while len >= 128 {
            (len as u8 | 0x80).write_le(w)?;
            len >>= 7;
        }
        (len as u8).write_le(w)?;
        w.write_all(self.0.as_bytes())?;
        Ok(())
    }
}

impl CalculateMetadata for Text {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, self.length() + self.0.len())
    }
}

// TNet.Serialization.WriteInt encodes 0..254 in a byte. A leading FF
// introduces a signed LE Int32, including negative map seeds and coordinates.
#[derive(Clone, Copy, Serialize)]
#[serde(transparent)]
pub(super) struct Compact(pub i32);

impl BinRead for Compact {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(r: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        match u8::read_le(r)? {
            255 => {
                let v = i32::read_le(r)?;
                if (0..255).contains(&v) {
                    return Err(invalid("Noncanonical TNet integer"));
                }
                Ok(Self(v))
            }
            n => Ok(Self(n.into())),
        }
    }
}

impl CalculateMetadata for Compact {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, if (0..255).contains(&self.0) { 1 } else { 5 })
    }
}
