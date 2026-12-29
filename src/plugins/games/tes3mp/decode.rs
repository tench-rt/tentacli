//! Field offsets refer to the unmodified TES3MP message after the opcode.
//! Compressed fields may share bytes. Preserve their exact MSB-first ranges.

use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Cursor;
use std::ops::Range;

use super::{opcodes::Opcode, wire::Bits};
use crate::client::prelude::*;

pub(super) struct Decoder<'a> {
    input: Bits<'a>,
    ranges: HashMap<String, Range<usize>>,
    path: String,
    elements: usize,
}

impl<'a> Decoder<'a> {
    pub fn new(body: &'a [u8]) -> Self {
        Self {
            input: Bits::new(body),
            ranges: HashMap::new(),
            path: String::new(),
            elements: 0,
        }
    }

    pub fn field<T>(&mut self, key: &str, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let len = self.path.len();
        if len > 0 {
            self.path.push('/');
        }
        self.path.push_str(key);
        let start = self.input.pos;
        let result = read(self)?;
        if self.input.pos > start {
            self.ranges.insert(self.path.clone(), start..self.input.pos);
        }
        self.path.truncate(len);
        Ok(result)
    }

    pub fn array<T>(
        &mut self,
        key: &str,
        n: usize,
        mut read: impl FnMut(&mut Self, usize) -> Result<T>,
    ) -> Result<Vec<T>> {
        // A local limit on JSON expansion, independent of server limits.
        // Cap nested lists too. Even 3000 actors with all 19 slots use
        // only 60,000 entries, including the actor list itself.
        ensure!(
            n <= 4096 && n <= self.input.left() && self.elements + n <= 100_000,
            "Invalid TES3MP {key} count {n}"
        );
        self.elements += n;
        self.field(key, |d| {
            (0..n)
                .map(|i| d.field(&i.to_string(), |d| read(d, i)))
                .collect()
        })
    }

    pub fn flag(&mut self, key: &str) -> Result<bool> {
        self.field(key, |d| Ok(d.input.read(1)? != 0))
    }

    pub fn u8(&mut self, key: &str) -> Result<u8> {
        self.field(key, |d| Ok(d.input.read(8)? as u8))
    }

    pub fn u16(&mut self, key: &str) -> Result<u16> {
        self.field(key, |d| Ok(d.input.read(16)? as u16))
    }

    pub fn u32(&mut self, key: &str) -> Result<u32> {
        self.field(key, |d| Ok(d.input.read(32)? as u32))
    }

    pub fn i32(&mut self, key: &str) -> Result<i32> {
        Ok(self.u32(key)? as i32)
    }

    pub fn u64(&mut self, key: &str) -> Result<u64> {
        self.field(key, |d| d.input.read(64))
    }

    pub fn compressed<const N: usize>(&mut self, key: &str) -> Result<[u8; N]> {
        self.field(key, |d| d.input.compressed())
    }

    pub fn float(&mut self, key: &str) -> Result<f32> {
        self.field(key, Self::float_component)
    }

    pub fn float_component(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.input.read(32)? as u32))
    }

    pub fn double(&mut self, key: &str) -> Result<f64> {
        Ok(f64::from_bits(self.u64(key)?))
    }

    pub fn count(&mut self) -> Result<usize> {
        Ok(self.u32("count")? as usize)
    }

    pub fn text(&mut self, key: &str) -> Result<String> {
        self.field(key, |d| {
            let len = d.input.read(16)? as usize;
            Ok(String::from_utf8_lossy(d.input.aligned(len)?).into_owned())
        })
    }

    pub fn string(&mut self, key: &str) -> Result<String> {
        self.field(key, |d| d.input.string())
    }

    pub fn bytes(&mut self, key: &str, n: usize) -> Result<usize> {
        self.field(key, |d| {
            ensure!(n <= d.input.left() / 8, "Truncated TES3MP {key}");
            d.input.pos += n * 8;
            Ok(n)
        })
    }

    // BitStream::Write<T> endian-swaps a C++ aggregate as ONE value, even
    // for arrays. Read its reversed, little-endian layout with BinRead, then
    // project each member back to its physical bits in the original message.
    pub fn record<T, const N: usize>(&mut self, key: &str, compressed: bool) -> Result<T>
    where
        T: for<'b> BinRead<Args<'b> = ()> + CalculateMetadata,
    {
        self.field(key, |d| {
            let start = d.input.pos;
            let mut network = if compressed {
                d.input.compressed::<N>()?
            } else {
                let mut bytes = [0u8; N];
                for b in &mut bytes {
                    *b = d.input.read(8)? as u8;
                }
                bytes
            };
            let end = d.input.pos;
            network.reverse();
            let mut cursor = Cursor::new(network);
            let record = T::read_le(&mut cursor)?;
            ensure!(cursor.position() == N as u64, "Wrong TES3MP record size");
            // A leading zero in the host representation costs one flag
            // rather than eight bits. The final nibble has its own flag.
            let skipped = if compressed {
                ((8 * N + 1) - (end - start)) / 7
            } else {
                0
            };
            let payload = start + skipped + usize::from(compressed);
            let mut context = MetadataContext::default();
            record.calculate(&mut context);
            for (field, meta) in context.metadata {
                let a = meta.offset;
                let b = a + meta.size;
                ensure!(b <= N, "Invalid field in TES3MP aggregate");
                let span = if b <= skipped {
                    start + a..start + b
                } else if a < skipped {
                    // The prefix and the low bytes of the number meet at
                    // opposite ends of this aggregate.
                    payload + (N - b) * 8..end
                } else {
                    payload + (N - b) * 8..(payload + (N - a) * 8).min(end)
                };
                if !span.is_empty() {
                    d.ranges.insert(format!("{}/{field}", d.path), span);
                }
            }
            Ok(record)
        })
    }

    fn finish(mut self, mut value: Value) -> Result<(String, HashMap<String, Range<usize>>)> {
        if self.input.left() >= 8 {
            value["trailing_bits"] = self.input.left().into();
            self.ranges.insert(
                "trailing_bits".into(),
                self.input.pos..self.input.data.len() * 8,
            );
        }
        Ok((serde_json::to_string(&value)?, self.ranges))
    }
}

// RequestData contains just the addressed GUID. It must not be interpreted
// as an empty player update or create a synthetic player in Object Observer.
pub(super) fn packet(
    packet: &mut Packet,
    read: impl FnOnce(&mut Decoder<'_>) -> Result<Value>,
) -> Result<()> {
    let mut d = Decoder::new(&packet.content.body);
    let guid = d.u64("guid")?;
    let id = u8::try_from(&packet.metadata.opcode)?;
    let fields = if d.input.left() == 0 && id != Opcode::ID_USER_DISCONNECTED {
        json!({"request": true})
    } else {
        read(&mut d)?
    };
    let mut value = json!({"guid": guid});
    if let Value::Object(map) = fields {
        value.as_object_mut().unwrap().extend(map);
    }
    let (json, ranges) = d.finish(value)?;
    let mut offsets = HashMap::with_capacity(ranges.len());
    let mut bits = HashMap::new();
    for (key, span) in ranges {
        offsets.insert(key.clone(), MetadataValue::from_bits(&span));
        if span.start % 8 != 0 || span.end % 8 != 0 {
            bits.insert(key, span);
        }
    }
    packet.set_offset_info(offsets);
    packet.metadata.bit_ranges = bits;
    packet.metadata.msb_first = true;
    packet.set_json(json);
    Ok(())
}

// Keep the async boundary identical for stateless bit-packed handlers.
// Each message module supplies its own format and conditional fields.
macro_rules! handler {
    ($decode:expr) => {
        pub(super) struct Handler;

        #[async_trait::async_trait]
        impl $crate::client::packet::PacketHandler for Handler {
            async fn handle(
                &mut self,
                packet: &mut $crate::client::packet::Packet,
                _: $crate::client::SharedContext,
            ) -> anyhow::Result<Vec<$crate::client::types::HandlerOutput>> {
                $crate::plugins::games::tes3mp::decode::packet(packet, $decode)?;
                Ok(vec![])
            }
        }
    };
}

pub(super) use handler;

#[derive(BinRead, Serialize, FieldsMetadata)]
pub(super) struct Stat {
    // ESM::StatState<float>. Modifier semantics depend on the stat family.
    base: f32,
    modifier: f32,
    current: f32,
    damage: f32,
    progress: f32,
}

pub(super) fn equipment_item(d: &mut Decoder<'_>, compressed: bool) -> Result<Value> {
    // PacketActorEquipment uses plain RakStrings, PacketPlayerEquipment
    // uses compressed ones. The charge sentinel -1 means fully charged.
    let id = if compressed {
        d.string("ref_id")?
    } else {
        d.text("ref_id")?
    };
    Ok(json!({
        "ref_id": id,
        "count": d.i32("count")?,
        "charge": d.i32("charge")?,
        "enchantment_charge": d.float("enchantment_charge")?
    }))
}

// Common aggregates shared by player, actor and object handlers.
#[derive(BinRead, Serialize, FieldsMetadata)]
pub(super) struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
pub(super) struct Position {
    // ESM::Position uses world units (+Z up), followed by XYZ Euler angles
    // in radians. A direction record instead holds movement and turn inputs.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub rotation_x: f32,
    pub rotation_y: f32,
    pub rotation_z: f32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct CellData {
    flags: i32,
    x: i32,
    y: i32,
}

impl Decoder<'_> {
    // Targets share a discriminator, but only some carry a display name.
    // Death packets compress it, while ObjectActivate/Hit use a RakString.
    pub fn subject(&mut self) -> Result<Value> {
        if self.flag("player")? {
            Ok(json!({"player": true, "guid": self.u64("guid")?}))
        } else {
            let mut value = self.reference()?;
            value["player"] = false.into();
            Ok(value)
        }
    }

    pub fn reference(&mut self) -> Result<Value> {
        Ok(json!({
            "ref_id": self.string("ref_id")?,
            "ref_num": self.u32("ref_num")?,
            "mp_num": self.u32("mp_num")?
        }))
    }

    pub fn target(&mut self, key: &str) -> Result<Value> {
        self.field(key, |d| {
            let mut value = d.subject()?;
            if value["player"] == false {
                value["name"] = d.string("name")?.into();
            }
            Ok(value)
        })
    }

    pub fn variable(&mut self) -> Result<Value> {
        // VARIABLE_TYPE (BaseStructs.hpp) stores both short and long
        // as 32-bit integers. Type 2 uses an IEEE 754 single instead.
        let kind = self.u8("variable_type")?;
        let value = match kind {
            0 | 1 => json!(self.i32("value")?),
            2 => json!(self.float("value")?),
            _ => anyhow::bail!("Invalid TES3MP variable type {kind}"),
        };
        Ok(json!({"variable_type": kind, "value": value}))
    }

    pub fn position(&mut self, key: &str) -> Result<Position> {
        self.record::<Position, 24>(key, true)
    }

    pub fn cell(&mut self, key: &str) -> Result<Value> {
        self.field(key, |d| {
            // ESM::Cell::Interior is bit 0. Interiors are keyed by name,
            // exteriors by grid coordinates even when regions share a name.
            let data = d.record::<CellData, 12>("data", true)?;
            let name = d.string("name")?;
            Ok(json!({"data": data, "name": name, "interior": data.flags&1!=0}))
        })
    }
}
