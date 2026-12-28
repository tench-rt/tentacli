use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::entity::Reference;
use super::fields::TailText;
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct FixtureProcessor;

impl Processor for FixtureProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::ASSO | Opcode::CAUO | Opcode::WRKO | Opcode::MBXO | Opcode::DAED => {
                |p| Reference::unpack(p).map(drop)
            }
            Opcode::ASCL | Opcode::CAUC | Opcode::WRKC | Opcode::MBXC | Opcode::LKEY => {
                |p| Interaction::unpack(p).map(drop)
            }
            Opcode::LEAF => |p| Leaves::unpack(p).map(drop),
            Opcode::SIGN => |p| Sign::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

// Open notifications contain only the fixture UID. A close notification
// and a key check also identify the interacting player by slot.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Interaction {
    player: u8,
    uid: u32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Leaves {
    uid: u32,
    // Stage 1 sets skills 3/4. Stage 2 sets skills 7/8.
    stage: u8,
    first: u8,
    second: u8,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Sign {
    uid: u32,
    // The client looks up this key in its own sign text table.
    key: TailText,
}
