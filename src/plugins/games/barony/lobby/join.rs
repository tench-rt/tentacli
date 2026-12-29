use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::super::{config::Config, frame, opcodes::Opcode};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::PaddedText;

// MainMenu.cpp reserves fixed C strings, three character words, a slot
// and three save identifiers. The four-byte JOIN tag is outside the body.
pub(in crate::plugins::games::barony) const JOIN_BODY: usize = 32 + 3 * 4 + 8 + 1 + 3 * 4;

// The host relays a compact character record to existing lobby players.
// Class and sex shrink to u8 and race/appearance become separate bytes.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // New peer slot announced by the host to existing clients.
    player: u8,
    class: u8,
    sex: u8,
    // Appearance comes before race in this compact host announcement.
    appearance: u8,
    race: u8,
    name: PaddedText<32>,
}

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[name(JOIN)]
#[opcode(Text(Opcode::JOIN.into()))]
#[bw(big)]
struct Outgoing {
    name: PaddedText<32>,
    class: u32,
    sex: u32,
    // Bits 0..7 select the race and 8..15 the cosmetic variant (MainMenu.cpp).
    race_and_appearance: u32,
    // Fixed eight-byte client version buffer including any NUL padding.
    version: PaddedText<8>,
    // Zero requests a free slot for a new game.
    slot: u8,
    // Save identity fields used to match the requested run. A fresh join sends three zero
    // words.
    map_seed: u32,
    savegame_key: u32,
    lobby_key: u32,
}

pub(super) fn request(config: &Config) -> anyhow::Result<Packet> {
    let c = &config.character;
    let mut packet = Outgoing {
        name: PaddedText::new(&c.name)?,
        class: c.class,
        sex: c.sex as u32,
        // The host reads race in bits 0..7 and appearance in bits 8..15.
        race_and_appearance: u32::from(c.race) | (u32::from(c.appearance) << 8),
        version: PaddedText::new(&config.connection.version)?,
        // Any free slot in a new game. Saved lobbies require matching keys.
        slot: 0,
        map_seed: 0,
        savegame_key: 0,
        lobby_key: 0,
    }
    .pack()?;
    frame::outgoing(&mut packet)?;
    Ok(packet)
}

fn read_request(packet: &mut Packet) -> anyhow::Result<()> {
    let request = Outgoing::read_be(&mut std::io::Cursor::new(&packet.content.body))?;
    packet.set_offset_info(request.extract_metadata());
    packet.set_json(serialize_packet_json(&request)?);
    Ok(())
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, read_request)?;
    Ok(())
}
