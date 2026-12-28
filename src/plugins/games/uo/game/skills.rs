use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::{opcodes::Opcode, protocol};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::SKILLS => |packet, _| Skills::unpack(packet).map(drop),
        Opcode::UPDATE_SKILL_DATA => protocol::inspect,
        _ => return None,
    }))
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Skills {
    update_type: u8,
    #[br(parse_with = read_skills, args(update_type))]
    skills: Vec<Skill>,
    // Only full lists consume a zero skill ID in read_skills.
    #[br(calc = (!is_delta(update_type)).then_some(0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    terminator: Option<u16>,
}

#[derive(Serialize, FieldsMetadata)]
struct Skill {
    id: u16,
    current: u16,
    base: u16,
    lock: u8,
    cap: Option<u16>,
}

fn is_delta(update_type: u8) -> bool {
    // Lists use one-based IDs with a zero terminator. Delta packets contain
    // one zero-based ID, so a zero ID there is a real skill.
    matches!(update_type, 0xDF | 0xFF)
}

#[binrw::parser(reader, endian)]
fn read_skills(update_type: u8) -> binrw::BinResult<Vec<Skill>> {
    let delta = is_delta(update_type);
    let capped = matches!(update_type, 0x02 | 0xDF);
    let mut skills = Vec::new();
    loop {
        let id = u16::read_options(reader, endian, ())?;
        if !delta && id == 0 {
            break;
        }
        skills.push(Skill {
            id,
            current: u16::read_options(reader, endian, ())?,
            base: u16::read_options(reader, endian, ())?,
            lock: u8::read_options(reader, endian, ())?,
            cap: if capped {
                Some(u16::read_options(reader, endian, ())?)
            } else {
                None
            },
        });
        if delta {
            break;
        }
    }
    Ok(skills)
}
