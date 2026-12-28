use crate::client::Packet;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Text, dialogs, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::OPEN_MENU => |packet, _| protocol::read(packet, |f, _| dialogs::menu(f)),
        Opcode::SIGN_GUMP => layout!(serial: u32, gump: u16, text: text16, caption: text16),
        Opcode::OPEN_URL => layout!(url: remainder_text(Text::Utf8)),
        Opcode::TIP => layout!(kind: u8, id: u32, message: text16),
        Opcode::TEXT_ENTRY => layout!(
            serial: u32,
            parent: u8,
            button: u8,
            text: text16,
            cancel: boolean,
            style: u8,
            limit: u32,
            description: text16
        ),
        Opcode::DISPLAY_GUMP | Opcode::COMPRESSED_GUMP => {
            |packet, _| protocol::read(packet, dialogs::gump)
        }
        Opcode::OBJECT_HELP => object_help,
        Opcode::TARGET | Opcode::MAHJONG => protocol::inspect,
        _ => return None,
    }))
}

fn object_help(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        layout!(f, serial: u32, text: terminated(Text::Big));
        if f.has("terminator") {
            f.u16("terminator")?;
        }
        Ok(())
    })
}
