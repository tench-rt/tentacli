use binrw::BinWrite;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::{FixedString, Skip, ipv4};
use crate::plugins::games::uo::inspection::masks;
use crate::plugins::games::uo::message;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CREATE_CHARACTER)]
#[opcode(U8(Opcode::CREATE_CHARACTER))]
#[bw(big)]
struct Outgoing {
    // Classic client creation marker 0xEDEDEDED, also present before a PLAY_CHARACTER name.
    marker: u32,
    reserved: u32,
    // Fixed zero in the ClassicUO preset. This byte precedes the 30-byte name.
    login_count: u8,
    name: FixedString<30>,
    #[serde(flatten)]
    skip: Skip<2>,
    // Supported client maps and expansion capabilities (masks::CLIENT).
    #[serde(serialize_with = "masks::client")]
    client_flags: u32,
    // Client family selector, separate from the set of supported maps.
    client_type: u32,
    reserved2: u32,
    // Character creation preset. This builder uses 1 for the warrior template.
    profession: u8,
    #[serde(flatten)]
    skip2: Skip<15>,
    // The low bit encodes gender. The higher bits encode race using a client-version-specific
    // offset.
    race_gender: u8,
    // Initial stat allocation in strength, dexterity, intelligence order.
    strength: u8,
    dexterity: u8,
    intelligence: u8,
    // Each starting skill consumes an ID and a point allocation. 0x00 sends three pairs and
    // 0xF8 sends four.
    skills: Vec<Skill>,
    // Skin color, then independent graphic and color pairs for hair and beard.
    skin_hue: u16,
    hair: u16,
    hair_hue: u16,
    beard: u16,
    beard_hue: u16,
    // Starting location index from the shard character list.
    city: u16,
    // Zero-based account character slot. Empty names still occupy a slot.
    slot: u32,
    // Four IPv4 octets in network order.
    #[serde(serialize_with = "ipv4")]
    client_ip: u32,
    // Palette indices for the starting shirt and trousers.
    shirt_hue: u16,
    pants_hue: u16,
}

#[derive(BinWrite, Serialize, FieldsMetadata)]
#[bw(big)]
struct Skill {
    // Zero-based skill number in the shard skill table.
    id: u8,
    // Starting points in whole units, unlike the tenths used in later skill updates.
    value: u8,
}

pub(super) fn create(config: &Config, city: u8) -> anyhow::Result<Vec<HandlerOutput>> {
    let name = config
        .common
        .new_character_name
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("Missing new_character_name"))?;

    let version = config.game.version;
    let modern = version >= [7, 0, 16, 0];

    // The warrior preset uses three skill pairs in 0x00 and four in 0xF8 (7.0.16.0+).
    let skills = if modern {
        vec![(1, 30), (17, 30), (40, 30), (27, 30)]
    } else {
        vec![(40, 50), (27, 30), (17, 20)]
    };

    let create = Outgoing {
        marker: super::super::CHARACTER_MARKER,
        // ClassicUO follows the marker with four FF bytes and a zero login count.
        reserved: u32::MAX,
        login_count: 0,
        name: FixedString::new(name)?,
        skip: Skip::default(),
        client_flags: super::select_character::client_flags(version),
        client_type: 1,
        reserved2: 0,
        profession: 1,
        skip2: Skip::default(),
        // ClassicUO encodes a male human as 0 before 7.0.0.0 and 2 thereafter.
        // The low bit holds gender, the remaining bits encode race.
        race_gender: if version >= [7, 0, 0, 0] { 2 } else { 0 },
        strength: if modern { 45 } else { 40 },
        dexterity: if modern { 35 } else { 30 },
        intelligence: 10,
        skills: skills
            .into_iter()
            .map(|(id, value)| Skill { id, value })
            .collect(),
        // Appearance defaults for this preset. These IDs can vary by character.
        skin_hue: 0x03EA,
        hair: 0x203B,
        hair_hue: 0x044E,
        beard: 0,
        beard_hue: 0,
        city: city.into(),
        slot: 0,
        client_ip: config.game.my_ip.into(),
        shirt_hue: 0x0353,
        pants_hue: 0x01BB,
    };

    let mut packet = if modern {
        create.pack()?
    } else {
        create.pack_with(
            "CREATE_CHARACTER_OLD",
            PacketOpcode::U8(Opcode::CREATE_CHARACTER_OLD),
        )?
    };

    crate::plugins::games::uo::protocol::inspect(&mut packet, config)?;

    Ok(vec![
        message(MsgType::Info, format!("Creating character \"{name}\"")),
        packets(vec![packet]),
    ])
}
