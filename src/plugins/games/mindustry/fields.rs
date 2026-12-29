use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, Write};

use anyhow::{Result, ensure};
use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::Serialize;
use serde_json::Value;

use crate::client::prelude::*;

// A snapshot has one cursor and no per-record length. Anchor derived offsets
// at the current position, including the snapshot header in the displayed body.
pub(super) struct Fields<'a> {
    pub input: Cursor<&'a [u8]>,
    pub offsets: HashMap<String, MetadataValue>,
}

impl<'a> Fields<'a> {
    pub fn new(body: &'a [u8]) -> Self {
        Self {
            input: Cursor::new(body),
            offsets: HashMap::new(),
        }
    }

    pub fn pos(&self) -> usize {
        self.input.position() as usize
    }

    pub fn remaining(&self) -> usize {
        self.input.get_ref().len().saturating_sub(self.pos())
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let start = self.pos();
        ensure!(
            n <= self.remaining(),
            "Truncated Mindustry field at {start}"
        );
        self.input.set_position((start + n) as u64);
        Ok(&self.input.get_ref()[start..start + n])
    }

    pub fn span(&mut self, key: &str, start: usize) {
        self.offsets.insert(
            key.to_string(),
            MetadataValue {
                offset: start,
                size: self.pos() - start,
            },
        );
    }

    pub fn field<T>(&mut self, key: &str) -> Result<T>
    where
        T: BinRead,
        for<'b> T::Args<'b>: Default,
    {
        let start = self.pos();
        let value = T::read_be(&mut self.input)?;
        self.span(key, start);
        Ok(value)
    }

    pub fn record<T>(&mut self, prefix: &str) -> Result<T>
    where
        T: BinRead + ExtractMetadata,
        for<'b> T::Args<'b>: Default,
    {
        let start = self.pos();
        let value = T::read_be(&mut self.input)?;
        for (key, mut meta) in value.extract_metadata() {
            meta.offset += start;
            self.offsets.insert(format!("{prefix}{key}"), meta);
        }
        Ok(value)
    }

    pub fn append<T>(&mut self, prefix: &str, row: &mut Value) -> Result<T>
    where
        T: BinRead + Serialize + ExtractMetadata,
        for<'b> T::Args<'b>: Default,
    {
        let value = self.record::<T>(prefix)?;
        let Value::Object(fields) = serde_json::to_value(&value)? else {
            anyhow::bail!("Expected a structured Mindustry record");
        };
        row.as_object_mut().expect("record object").extend(fields);
        Ok(value)
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Snapshot {
    // Number of records sharing the snapshot payload. Records have no individual length
    // prefix.
    pub count: u16,
    // Byte count for all records combined, excluding these two header words
    // (TypeIO.writeBytes).
    pub length: u16,
}

impl Snapshot {
    pub fn read_header(fields: &mut Fields<'_>) -> Result<Self> {
        let header = fields.record::<Self>("")?;
        ensure!(
            usize::from(header.length) == fields.remaining(),
            "Snapshot length mismatch"
        );
        Ok(header)
    }
}

// TypeIO.writeString uses a presence byte followed by DataOutput.writeUTF.
// Java's length counts modified UTF-8 bytes, including six bytes per emoji.
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub(super) struct Text(pub Option<String>);

impl From<&str> for Text {
    fn from(value: &str) -> Self {
        Self(Some(value.to_owned()))
    }
}

pub(super) fn read_utf<R: Read + Seek>(reader: &mut R) -> BinResult<String> {
    let len = u16::read_be(reader)? as usize;
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes)?;
    cesu8::from_java_cesu8(&bytes)
        .map(|s| s.into_owned())
        .map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid Java UTF string").into()
        })
}

impl BinRead for Text {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(reader: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        Ok(Self(match u8::read_be(reader)? {
            0 => None,
            1 => Some(read_utf(reader)?),
            _ => {
                return Err(binrw::Error::AssertFail {
                    pos: reader.stream_position()? - 1,
                    message: "Invalid TypeIO string tag".into(),
                });
            }
        }))
    }
}

impl BinWrite for Text {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(&self, writer: &mut W, _: Endian, _: ()) -> BinResult<()> {
        u8::from(self.0.is_some()).write_be(writer)?;
        if let Some(value) = &self.0 {
            let bytes = cesu8::to_java_cesu8(value);
            let len = u16::try_from(bytes.len()).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Mindustry string too long",
                )
            })?;
            len.write_be(writer)?;
            writer.write_all(&bytes)?;
        }
        Ok(())
    }
}

impl CalculateMetadata for Text {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let size = self
            .0
            .as_ref()
            .map_or(1, |s| 3 + cesu8::to_java_cesu8(s).len());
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
