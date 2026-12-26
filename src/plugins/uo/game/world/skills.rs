use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Skills {
    update_type: u8,
    #[br(parse_with = read_skills, args(update_type))]
    skills: Vec<Skill>,
}

#[derive(Serialize, FieldsMetadata)]
struct Skill {
    id: u16,
    current: u16,
    base: u16,
    lock: u8,
    cap: Option<u16>,
}

#[binrw::parser(reader, endian)]
fn read_skills(update_type: u8) -> binrw::BinResult<Vec<Skill>> {
    // Lists use one-based IDs with a zero terminator. Delta packets contain
    // one zero-based ID, so a zero ID there is a real skill.
    let delta = matches!(update_type, 0xDF | 0xFF);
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
