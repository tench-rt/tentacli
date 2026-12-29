//! Self-describing TNet values used in player profiles, server options
//! and typed collections inside remote calls. Only read data. Type names
//! select known wire layouts and never trigger runtime deserialization.

use std::io::{Read, Seek};

use binrw::{BinRead, BinResult, Endian};
use serde::Serialize;
use serde_json::{Value, json};

use super::fields::{Compact, Text, invalid};
use crate::client::prelude::*;

pub(super) type Data = ValueField<false>;
pub(super) type Node = ValueField<true>;

pub(super) fn child<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node["children"]
        .as_array()?
        .iter()
        .find(|child| child["name"] == key)?
        .get("value")
}

// Server options use Write(DataNode) directly. Player data instead uses
// WriteObject, with a leading tag (0 for null, 14 for a DataNode).
#[derive(Serialize)]
#[serde(transparent)]
pub(super) struct ValueField<const NODE: bool> {
    pub value: Value,
    #[serde(skip)]
    size: usize,
    #[serde(skip)]
    spans: Vec<(String, MetadataValue)>,
}

impl<const NODE: bool> BinRead for ValueField<NODE> {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(r: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        let start = r.stream_position()?;
        let mut decoder = Decoder {
            r,
            start,
            spans: Vec::new(),
            budget: 65536,
        };
        let value = if NODE {
            decoder.node("", 0)?
        } else {
            decoder.tagged("", 0)?
        };
        let size = decoder.offset()?;
        Ok(Self {
            value,
            size,
            spans: decoder.spans,
        })
    }
}

impl<const NODE: bool> CalculateMetadata for ValueField<NODE> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        for (suffix, span) in &self.spans {
            ctx.metadata.insert(
                format!("{}{suffix}", ctx.current_key),
                MetadataValue {
                    offset: ctx.offset + span.offset,
                    size: span.size,
                },
            );
        }
        ctx.offset += self.size;
        ctx
    }
}

struct Decoder<'a, R> {
    r: &'a mut R,
    start: u64,
    spans: Vec<(String, MetadataValue)>,
    budget: usize,
}

impl<R: Read + Seek> Decoder<'_, R> {
    fn offset(&mut self) -> BinResult<usize> {
        Ok((self.r.stream_position()? - self.start) as usize)
    }

    fn mark(&mut self, path: &str, from: usize) -> BinResult<()> {
        let size = self.offset()? - from;
        if size > 0 {
            self.spans
                .push((path.to_owned(), MetadataValue { offset: from, size }));
        }
        Ok(())
    }

    // Local inspection limits, independent of the TNet frame length. Count
    // nodes as well as collections so a corrupt repeated type stays bounded.
    fn consume(&mut self, depth: usize) -> BinResult<()> {
        if depth > 24 || self.budget == 0 {
            return Err(invalid("TNet data exceeds the inspection limits"));
        }
        self.budget -= 1;
        Ok(())
    }

    fn count(&mut self) -> BinResult<usize> {
        let n = Compact::read_le(self.r)?.0;
        if n < 0 || n as usize > self.budget {
            return Err(invalid("Invalid TNet collection length"));
        }
        Ok(n as usize)
    }

    fn text(&mut self, path: &str) -> BinResult<String> {
        let start = self.offset()?;
        let value = Text::read_le(self.r)?.0;
        self.mark(path, start)?;
        Ok(value)
    }

    fn node(&mut self, path: &str, depth: usize) -> BinResult<Value> {
        self.consume(depth)?;
        let name = self.text(&format!("{path}/name"))?;
        if name.is_empty() {
            return Ok(Value::Null);
        }
        let value = self.tagged(&format!("{path}/value"), depth + 1)?;
        let mut children = Vec::new();
        for index in 0..self.count()? {
            children.push(self.node(&format!("{path}/children/{index}"), depth + 1)?);
        }
        Ok(Value::Object(
            [
                ("name".to_owned(), Value::String(name)),
                ("value".to_owned(), value),
                ("children".to_owned(), Value::Array(children)),
            ]
            .into_iter()
            .collect(),
        ))
    }

    fn tag(&mut self) -> BinResult<(u8, String)> {
        let tag = u8::read_le(self.r)?;
        let name = if tag > 250 {
            Text::read_le(self.r)?.0
        } else {
            String::new()
        };
        Ok((tag, name))
    }

    fn tagged(&mut self, path: &str, depth: usize) -> BinResult<Value> {
        let (tag, name) = self.tag()?;
        if tag == 0 {
            // Null has no payload. Its single type byte is the entire
            // replacement value, e.g. when SyncPlayerData clears a profile.
            let start = self.offset()? - 1;
            self.mark(path, start)?;
        }
        self.value(path, depth, tag, &name)
    }

    // TNet.Serialization.ReadObject. Prefix 98 is a TNet.List, 99 a
    // System.Collections.Generic.List, 100 an array. A homogeneous sequence
    // sends its type once. A heterogeneous one repeats it per element.
    fn collection(&mut self, path: &str, depth: usize, tag: u8) -> BinResult<Value> {
        let (element, name, shared) = if tag <= 100 {
            let (element, name) = self.tag()?;
            (element, name, u8::read_le(self.r)? == 1)
        } else {
            (tag - 100, String::new(), true)
        };
        let count = self.count()?;
        if shared && element == 0 && count > 0 {
            return Err(invalid("Missing TNet element type"));
        }
        let mut values = Vec::new();
        for i in 0..count {
            let key = format!("{path}/{i}");
            let value = if shared {
                self.value(&key, depth + 1, element, name.trim_end_matches("[]"))?
            } else {
                self.tagged(&key, depth + 1)?
            };
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn value(&mut self, path: &str, depth: usize, tag: u8, name: &str) -> BinResult<Value> {
        self.consume(depth)?;
        let start = self.offset()?;
        let value = match tag {
            0 => Value::Null,
            1 => (u8::read_le(self.r)? != 0).into(),
            2 => u8::read_le(self.r)?.into(),
            3 => u16::read_le(self.r)?.into(),
            4 => i32::read_le(self.r)?.into(),
            5 | 17 => u32::read_le(self.r)?.into(), // 17 references a TNObject.
            6 => f32::read_le(self.r)?.into(),
            7 => Text::read_le(self.r)?.0.into(),
            8..=11 | 13 | 21 | 23 => {
                let dimensions = match tag {
                    8 => 2,
                    9 => 3,
                    21 => 16,
                    23 => 6,
                    _ => 4,
                };
                let mut v = Vec::new();
                for i in 0..dimensions {
                    v.push(self.value(&format!("{path}/{i}"), depth + 1, 6, "")?);
                }
                Value::Array(v)
            }
            12 => json!(<[u8; 4]>::read_le(self.r)?),
            14 => self.node(path, depth + 1)?,
            15 => f64::read_le(self.r)?.into(),
            16 => i16::read_le(self.r)?.into(),
            18 => i64::read_le(self.r)?.into(),
            19 => u64::read_le(self.r)?.into(),
            // ObsInt is an opaque stored value, not a confirmed gameplay total.
            20 => json!({"stored":i32::read_le(self.r)?}),
            98..=123 => self.collection(path, depth, tag)?,
            253 | 254 if name == "NamedInt" || name == "Resource" => {
                // Resource.Serialize writes the opaque ObsInt storage word.
                // NamedInt.Serialize writes a plain signed stat value.
                let key = self.text(&format!("{path}/name"))?;
                let field = if name == "Resource" {
                    "stored"
                } else {
                    "value"
                };
                let value = self.value(&format!("{path}/{field}"), depth + 1, 4, "")?;
                json!({"name":key,(field):value})
            }
            253 | 254 if name == "PlayerItem" => self.item(path, depth + 1)?,
            253 | 254 if name == "GlobalManager+Mod" => {
                let name = self.text(&format!("{path}/name"))?;
                let version = self.value(&format!("{path}/version"), depth + 1, 4, "")?;
                let hash = self.text(&format!("{path}/hash"))?;
                json!({"name":name,"version":version,"hash":hash})
            }
            254 => {
                // Reflected fields (e.g. TownResource and GameTown.QuestEntry)
                // carry the field name followed by a fresh WriteObject tag.
                let mut fields = serde_json::Map::new();
                for _ in 0..self.count()? {
                    let key = Text::read_le(self.r)?.0;
                    if key.is_empty()
                        || key.contains('/')
                        || key.len() > 256
                        || fields.contains_key(&key)
                    {
                        return Err(invalid("Invalid reflected TNet field"));
                    }
                    let field = self.tagged(&format!("{path}/{key}"), depth + 1)?;
                    fields.insert(key, field);
                }
                Value::Object(fields)
            }
            _ => return Err(invalid(&format!("Unsupported TNet value {tag} {name}"))),
        };
        self.mark(path, start)?;
        Ok(value)
    }

    // PlayerItem.Serialize includes two counted lists of compact stats.
    // The following -1 means an embedded DataNode. Old clients send a
    // positive number of legacy mod names instead. A quest follows either form.
    fn item(&mut self, path: &str, depth: usize) -> BinResult<Value> {
        let mut item = json!({});
        for field in ["name", "type", "icon", "info"] {
            item[field] = self.text(&format!("{path}/{field}"))?.into();
        }
        item["gold"] = self.value(&format!("{path}/gold"), depth, 3, "")?;
        item["quality"] = self.value(&format!("{path}/quality"), depth, 2, "")?;
        for field in ["stats", "salvage", "attachables"] {
            let mut list = Vec::new();
            for i in 0..self.count()? {
                self.consume(depth)?;
                let key = format!("{path}/{field}/{i}");
                if field == "attachables" {
                    list.push(self.text(&key)?.into());
                } else {
                    let name = self.text(&format!("{key}/name"))?;
                    let start = self.offset()?;
                    let value = Compact::read_le(self.r)?.0;
                    self.mark(&format!("{key}/value"), start)?;
                    list.push(json!({"name":name,"value":value}));
                }
            }
            item[field] = Value::Array(list);
        }
        let mods = Compact::read_le(self.r)?.0;
        if mods == -1 {
            item["data"] = self.tagged(&format!("{path}/data"), depth)?;
        } else if mods >= 0 && mods as usize <= self.budget {
            let mut names = Vec::new();
            for i in 0..mods {
                self.consume(depth)?;
                names.push(self.text(&format!("{path}/mods/{i}"))?);
            }
            item["mods"] = json!(names);
        } else {
            return Err(invalid("Invalid Windward item mod count"));
        }
        item["quest"] = self.tagged(&format!("{path}/quest"), depth)?;
        Ok(item)
    }
}
