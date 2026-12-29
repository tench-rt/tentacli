use std::io::{Cursor, Read, Seek, Write};

use anyhow::{Result, ensure};
use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::Serialize;
use serde_json::Value;

use crate::client::prelude::*;
use crate::plugins::games::windward::{
    fields::{Text, invalid, span},
    objects::{Key, World},
};

// TNObject.DecodeUID: the low byte of a LE UInt32 selects the remote
// function. The remaining three bytes identify a channel-local TNObject.
// Separate the spans so jumping to the UID never highlights the selector.
#[derive(BinRead, BinWrite, Serialize)]
#[serde(transparent)]
pub(crate) struct Uid(
    #[br(map=|b:[u8;3]| u32::from_le_bytes([b[0],b[1],b[2],0]))]
    #[bw(map=|n:&u32| {let [a,b,c,_]=n.to_le_bytes(); [a,b,c]})]
    pub u32,
);

impl CalculateMetadata for Uid {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, 3)
    }
}

// ReadArray writes a one-byte type before each argument. Validate it
// before interpreting the payload, and highlight only the payload bytes.
#[derive(Serialize)]
#[serde(transparent)]
pub(crate) struct Tagged<T, const TAG: u8>(pub T);

impl<T, const TAG: u8> From<T> for Tagged<T, TAG> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T, const TAG: u8> BinWrite for Tagged<T, TAG>
where
    T: for<'a> BinWrite<Args<'a> = ()>,
{
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(&self, w: &mut W, _: Endian, _: ()) -> BinResult<()> {
        TAG.write_le(w)?;
        self.0.write_le(w)
    }
}

impl<T, const TAG: u8> BinRead for Tagged<T, TAG>
where
    T: for<'a> BinRead<Args<'a> = ()>,
{
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(r: &mut R, _: Endian, _: ()) -> BinResult<Self> {
        let actual = u8::read_le(r)?;
        if actual != TAG {
            return Err(invalid(&format!(
                "Expected TNet argument type {TAG}, found {actual}"
            )));
        }
        Ok(Self(T::read_le(r)?))
    }
}

impl<T: CalculateMetadata, const TAG: u8> CalculateMetadata for Tagged<T, TAG> {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        ctx.offset += 1;
        self.0.calculate(ctx)
    }
}

pub(crate) type Flag = Tagged<u8, 1>;
pub(crate) type Byte = Tagged<u8, 2>;
pub(crate) type Int = Tagged<i32, 4>;
pub(crate) type UInt = Tagged<u32, 5>;
pub(crate) type Float = Tagged<f32, 6>;
pub(crate) type StringArg = Tagged<Text, 7>;
pub(crate) type Vector2 = Tagged<[f32; 2], 8>;
pub(crate) type Vector3 = Tagged<[f32; 3], 9>;
pub(crate) type Rotation = Tagged<[f32; 4], 11>;
pub(crate) type Long = Tagged<i64, 18>;

// The TNet envelope has already consumed exactly the argument count.
// Continue at that position in the original body. Absolute offsets are
// shared by live traffic, the saved-call burst and TEN replay.
pub(crate) fn arguments<T>(packet: &mut Packet, count: i32) -> Result<T>
where
    T: for<'a> BinRead<Args<'a> = ()> + Serialize + CalculateMetadata,
{
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    ensure!(
        row["argument_count"] == count,
        "Expected {count} TNet arguments, got {}",
        row["argument_count"]
    );
    let span = &packet.metadata.offsets_info["argument_count"];
    let mut cursor = Cursor::new(packet.content.body.as_slice());
    let offset = span.offset + span.size;
    cursor.set_position(offset as u64);
    let args = T::read_le(&mut cursor)?;
    ensure!(
        cursor.position() == packet.content.body.len() as u64,
        "Trailing bytes in TNet call"
    );
    let mut ctx = MetadataContext {
        offset,
        ..Default::default()
    };
    args.calculate(&mut ctx);
    ensure!(
        ctx.offset == packet.content.body.len(),
        "Invalid TNet argument spans"
    );
    packet.metadata.offsets_info.extend(ctx.metadata);
    if let Value::Object(fields) = serde_json::to_value(&args)? {
        row.as_object_mut().unwrap().extend(fields);
    }
    packet.set_json(serialize_packet_json(&row)?);
    Ok(args)
}

pub(crate) fn uid(row: &Value) -> u32 {
    // All call headers carry an unsigned UID decoded before dispatch.
    row["uid"].as_u64().unwrap_or_default() as u32
}

pub(crate) fn position(row: &mut Value) {
    // Unity world coordinates have Y up. Waterborne updates only carry X/Z.
    for (index, field) in ["x", "y", "z"].into_iter().enumerate() {
        row[field] = row["position"][index].clone();
    }
}

fn label(row: &Value, kind: &str, previous: Option<&Value>) -> String {
    if let Some(name) = row["unit_name"].as_str().filter(|n| !n.trim().is_empty()) {
        return name.to_owned();
    }
    let id = uid(row);
    let prefab = row["prefab"]
        .as_str()
        .or_else(|| previous?["prefab"].as_str())
        .filter(|p| !p.is_empty());
    let model = prefab
        .and_then(|path| path.rsplit('/').next())
        .unwrap_or(kind);
    if let (Some(x), Some(z)) = (row["x"].as_f64(), row["z"].as_f64()) {
        format!("{model} ({x:.1}, {z:.1}) #{id}")
    } else if let Some(index) = row["prefab_index"].as_u64().filter(|&n| n < 65535) {
        format!("{kind} model {index} #{id}")
    } else {
        format!("{model} #{id}")
    }
}

pub(crate) fn create(world: &mut World, row: &mut Value, kind: &'static str) {
    if row["position"].is_array() {
        position(row);
    }
    let id = uid(row);
    // A type-zero creation is transient. TNet never assigns it a UID.
    if id == 0 {
        return;
    }
    let key = Key::Entity(id);
    let name = label(row, kind, None);
    world.update(key, kind, name, row);
}

pub(crate) fn update(world: &mut World, row: &mut Value, fallback: &'static str) {
    let id = uid(row);
    if id == 0 {
        return;
    }
    let key = world.key(id);
    // A capture can start part-way through a channel. A generic health
    // update may arrive before the first ship-specific movement sample.
    let kind = match world.kind(key) {
        Some("Unit" | "Prefab") if matches!(fallback, "Ship" | "Town") => fallback,
        known => known.unwrap_or(fallback),
    };
    let previous = world.card(key);
    let name = match previous {
        Some(card)
            if kind == "Player"
                || card["unit_name"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty())
                || !row["x"].is_number() =>
        {
            world.name(key).unwrap_or(kind).to_owned()
        }
        _ => label(row, kind, previous),
    };
    world.update(key, kind, name, row);
}

pub(crate) fn target(world: &World, row: &mut Value) {
    let id = uid(row);
    world.reference(world.key(id), row);
    if let Some(sender) = row["sender_id"].as_i64() {
        world.participant(Key::Player(sender as i32), row);
    }
}
