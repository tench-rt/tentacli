use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{Fields, layout};

pub(super) fn inspect(f: &mut Fields, opcode: u8) -> anyhow::Result<()> {
    layout!(
        f,
        // ClassicUO.Send_CreateCharacter starts with 0xEDEDEDED, 0xFFFFFFFF and a zero login
        // counter.
        marker: u32,
        reserved: u32,
        login_count: u8,
        name: fixed(30),
        padding: skip(2),
        // Protocol features advertised by this client. The following words leave the
        // profession at its fixed offset.
        client_flags: client_mask,
        client_type: u32,
        reserved2: u32,
        // Starting profession template. The selected stats and skills also travel as
        // individual values.
        profession: u8,
        padding2: skip(15),
        // The low bit encodes gender. Race shares this byte and its mapping depends on the
        // client build.
        race_gender: u8,
        strength: u8,
        dexterity: u8,
        intelligence: u8
    );
    // The 0xF8 form has four skill ID and starting value pairs. The old 0x00 form has three.
    // Neither carries a count.
    let count = if opcode == Opcode::CREATE_CHARACTER {
        4
    } else {
        3
    };
    f.list("skills", count, |f| {
        layout!(f, id: u8, value: u8);
        Ok(())
    })?;
    layout!(
        f,
        // Palette choices are separate from the hair and beard art IDs. A zero art ID omits
        // that feature.
        skin_hue: hue,
        hair: u16,
        hair_hue: hue,
        beard: u16,
        beard_hue: hue,
        // Starting city index and account character slot are independent selectors. The IPv4
        // address occupies four bytes.
        city: u16,
        slot: u32,
        client_ip: ipv4,
        shirt_hue: hue,
        pants_hue: hue
    );
    Ok(())
}
