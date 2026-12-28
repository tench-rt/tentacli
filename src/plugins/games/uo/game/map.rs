use crate::client::Packet;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Text, dialogs, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::REMOVE_WAYPOINT => layout!(serial: u32),
        Opcode::DISPLAY_MAP | Opcode::MAP_DISPLAY => display_map,
        Opcode::MULTI_PLACEMENT => multi_placement,
        Opcode::QUEST_ARROW => quest_arrow,
        Opcode::CUSTOM_HOUSE => |packet, _| protocol::read(packet, |f, _| dialogs::house(f)),
        Opcode::WAYPOINT => layout!(
            serial: u32,
            x: u16,
            y: u16,
            z: i8,
            map: u8,
            kind: u16,
            ignore_object: bool_field(2),
            localized_text_id: u32,
            name: remainder_text(Text::Little)
        ),
        Opcode::MAP_DATA | Opcode::SHIP | Opcode::UPDATE_MULTI_DATA => protocol::inspect,
        _ => return None,
    }))
}

fn display_map(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, opcode| {
        layout!(
            f,
            serial: u32,
            graphic: u16,
            left: u16,
            top: u16,
            right: u16,
            bottom: u16,
            width: u16,
            height: u16
        );
        if opcode == Opcode::MAP_DISPLAY {
            f.u16("map")?;
        }
        Ok(())
    })
}

fn multi_placement(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        layout!(
            f,
            kind: u8,
            cursor: u32,
            flags: u8,
            reserved: reserved(11),
            multi: u16,
            offset_x: i16,
            offset_y: i16,
            offset_z: i16
        );
        if f.has("hue") {
            layout!(f, hue: u16, padding: skip(2));
        }
        Ok(())
    })
}

fn quest_arrow(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        layout!(f, active: boolean, x: u16, y: u16);
        if f.has("serial") {
            f.u32("serial")?;
        }
        Ok(())
    })
}
