use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::List;
use super::frame;
use super::lobby::LOBBY_SLOTS;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct PlayerProcessor;

impl Processor for PlayerProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::STAT => |p| PartyStats::unpack(p).map(drop),
            Opcode::ATTR => |p| Attributes::unpack(p).map(drop),
            Opcode::UPHP => |p| Health::unpack(p).map(drop),
            Opcode::UPMP => |p| Mana::unpack(p).map(drop),
            Opcode::HNGR => |p| Hunger::unpack(p).map(drop),
            Opcode::BNTY => |p| Bounties::unpack(p).map(drop),
            Opcode::SKIL => |p| Proficiency::unpack(p).map(drop),
            Opcode::ENSM => |p| Ensemble::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

// STAT has a record for each slot, including disconnected players.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PartyStats {
    players: [Vitals; LOBBY_SLOTS],
}

#[derive(BinRead, Serialize, FieldsMetadata)]
struct Vitals {
    hp: i16,
    max_hp: u16,
    mp: i16,
    max_mp: u16,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Attributes {
    player: u8,
    str: Attribute,
    dex: Attribute,
    con: Attribute,
    int: Attribute,
    per: Attribute,
    chr: Attribute,
    experience: u8,
    level: u8,
    hp: i16,
    max_hp: i16,
    mp: i16,
    max_mp: i16,
}

// Only -7..-1 denote penalties in net.cpp's ATTR handler. Bytes 0x80..0xf8
// represent high positive attributes despite the signed field.
#[derive(BinRead, FieldsMetadata)]
struct Attribute(i8);

impl Serialize for Attribute {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 <= -8 {
            serializer.serialize_u8(self.0 as u8)
        } else {
            serializer.serialize_i8(self.0)
        }
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Health {
    hp: i32,
    damage_source: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Mana {
    mp: i32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Hunger {
    hunger: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Bounties {
    player: u8,
    bounty_count: u8,
    #[br(count = bounty_count, map = |ids: Vec<u32>| List(ids))]
    #[serde(skip_serializing_if = "List::is_empty")]
    target_uids: List<u32>,
}

// SKIL stores the level and the notification bit in one byte.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Proficiency {
    player: u8,
    proficiency: u8,
    #[serde(serialize_with = "level")]
    proficiency_value: u8,
    #[br(calc = Notify(proficiency_value & 0x80 != 0))]
    notify: Notify,
}

fn level<S: serde::Serializer>(value: &u8, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u8(value & 0x7f)
}

#[derive(Serialize)]
struct Notify(bool);

impl CalculateMetadata for Notify {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                offset: ctx.offset - 1,
                size: 1,
            },
        );
        ctx
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Ensemble {
    #[br(parse_with = binrw::helpers::until_eof, map = |entries: Vec<EnsembleUpdate>| List(entries))]
    #[serde(skip_serializing_if = "List::is_empty")]
    ensemble_updates: List<EnsembleUpdate>,
}

// The low seven bits are a one-based player slot. No extra bytes follow it.
#[derive(BinRead, Serialize)]
struct EnsembleUpdate {
    encoded: u32,
    #[br(calc = (encoded & 0x7f) as i32 - 1)]
    player: i32,
}

impl CalculateMetadata for EnsembleUpdate {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let start = ctx.offset;
        for key in ["encoded", "player"] {
            ctx.metadata.insert(
                format!("{}/{key}", ctx.current_key),
                MetadataValue {
                    offset: start,
                    size: 4,
                },
            );
        }
        ctx.offset += 4;
        ctx
    }
}
