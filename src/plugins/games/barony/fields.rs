//! Field encodings shared by the v5.0.2 packet layouts.
use binrw::{BinRead, BinWrite};
use serde::{Serialize, Serializer};
use std::io::{Read, Seek};

use crate::client::prelude::{CalculateMetadata, MetadataContext, MetadataValue};

/// Keep the width of the wire value even when its JSON representation changes.
pub(super) fn span(ctx: &mut MetadataContext, size: usize) -> &mut MetadataContext {
    if size != 0 {
        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                offset: ctx.offset,
                size,
            },
        );
        ctx.offset += size;
    }
    ctx
}

pub(super) struct Fixed<T, const SCALE: u16>(T);

impl<T, const SCALE: u16> BinRead for Fixed<T, SCALE>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: binrw::Endian,
        _: (),
    ) -> binrw::BinResult<Self> {
        T::read_options(reader, endian, ()).map(Self)
    }
}

impl<T: Copy + Into<f64>, const SCALE: u16> Serialize for Fixed<T, SCALE> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0.into() / f64::from(SCALE))
    }
}

impl<T: CalculateMetadata, const SCALE: u16> CalculateMetadata for Fixed<T, SCALE> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        self.0.calculate(ctx)
    }
}

fn text(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end])
}

// Lobby names and versions consume the entire C buffer including its padding.
#[derive(BinRead, BinWrite)]
pub(super) struct PaddedText<const N: usize>([u8; N]);

impl<const N: usize> PaddedText<N> {
    pub fn new(value: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !value.is_empty() && value.len() < N && !value.as_bytes().contains(&0),
            "Expected a nonempty string of at most {} bytes without NUL",
            N - 1
        );
        let mut bytes = [0; N];
        bytes[..value.len()].copy_from_slice(value.as_bytes());
        Ok(Self(bytes))
    }
}

impl<const N: usize> Serialize for PaddedText<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&text(&self.0))
    }
}

impl<const N: usize> CalculateMetadata for PaddedText<N> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, N)
    }
}

// Chat and map names use the rest of the datagram, even if a NUL occurs early.
#[derive(BinRead)]
pub(super) struct TailText {
    #[br(parse_with = binrw::helpers::until_eof, assert(!bytes.is_empty()))]
    bytes: Vec<u8>,
}

impl TailText {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }
}

impl Serialize for TailText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&text(&self.bytes))
    }
}

impl CalculateMetadata for TailText {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, self.bytes.len())
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(bytes.len() * 3);
    for &byte in bytes {
        if !result.is_empty() {
            result.push(' ');
        }
        write!(result, "{byte:02X}").unwrap();
    }
    result
}

#[derive(BinRead)]
pub(super) struct HexTail(#[br(parse_with = binrw::helpers::until_eof)] pub(super) Vec<u8>);

impl HexTail {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for HexTail {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex(&self.0))
    }
}

impl CalculateMetadata for HexTail {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, self.0.len())
    }
}

// Keep a byte range for the whole list as well as each indexed child.
// The packet inspector can then select either a list or an individual UID.
#[derive(Serialize)]
pub(super) struct List<T>(pub Vec<T>);

impl<T> List<T> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T: CalculateMetadata> CalculateMetadata for List<T> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let start = ctx.offset;
        self.0.calculate(ctx);
        if ctx.offset > start {
            ctx.metadata.insert(
                ctx.current_key.clone(),
                MetadataValue {
                    offset: start,
                    size: ctx.offset - start,
                },
            );
        }
        ctx
    }
}
