use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::{Serialize, Serializer};
use std::borrow::Cow;
use std::io::{Read, Seek};

use crate::client::{CalculateMetadata, MetadataContext, MetadataValue};

/// Wire padding advances the cursor without creating a JSON or HEX field.
#[derive(BinRead, BinWrite, Serialize)]
pub(super) struct Skip<const N: usize> {
    #[serde(skip)]
    bytes: [u8; N],
}

impl<const N: usize> Default for Skip<N> {
    fn default() -> Self {
        Self { bytes: [0; N] }
    }
}

impl<const N: usize> CalculateMetadata for Skip<N> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        ctx.offset += N;
        ctx
    }
}

pub(super) fn ipv4<S: Serializer>(value: &u32, serializer: S) -> Result<S::Ok, S::Error> {
    std::net::Ipv4Addr::from(*value).serialize(serializer)
}

/// Zero-padded wire text. Keep the full field width for HEX highlighting.
#[derive(BinRead, BinWrite, Clone)]
pub(super) struct FixedString<const N: usize>(pub [u8; N]);

impl<const N: usize> FixedString<N> {
    pub fn new(value: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(value.len() <= N, "UO field exceeds {N} bytes");
        let mut bytes = [0; N];
        bytes[..value.len()].copy_from_slice(value.as_bytes());
        Ok(Self(bytes))
    }

    pub fn text(&self) -> Cow<'_, str> {
        let len = self.0.iter().position(|&b| b == 0).unwrap_or(N);
        String::from_utf8_lossy(&self.0[..len])
    }
}

impl<const N: usize> Serialize for FixedString<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text())
    }
}

impl<const N: usize> CalculateMetadata for FixedString<N> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        text_span(ctx, N)
    }
}

#[derive(Serialize)]
pub(super) struct UnicodeString(String);

impl BinRead for UnicodeString {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(reader: &mut R, endian: Endian, _: ()) -> BinResult<Self> {
        let mut units = Vec::new();
        loop {
            let unit = u16::read_options(reader, endian, ())?;
            if unit == 0 {
                return Ok(Self(String::from_utf16_lossy(&units)));
            }
            units.push(unit);
        }
    }
}

impl CalculateMetadata for UnicodeString {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        text_span(ctx, (self.0.encode_utf16().count() + 1) * 2)
    }
}

fn text_span(ctx: &mut MetadataContext, size: usize) -> &mut MetadataContext {
    ctx.metadata.insert(
        ctx.current_key.clone(),
        MetadataValue {
            size,
            offset: ctx.offset,
        },
    );
    ctx.offset += size;
    ctx
}
