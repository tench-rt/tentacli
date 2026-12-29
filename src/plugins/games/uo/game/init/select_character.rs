use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::{FixedString, Skip, ipv4};
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::inspection::masks;
use crate::plugins::games::uo::network::packets;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::{message, select};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Number of 60-byte account slots, including empty entries.
    slot_count: u8,
    #[br(count = slot_count)]
    slots: Vec<Slot>,
    // Number of possible starting locations for a newly created character.
    city_count: u8,
    #[br(count = city_count)]
    cities: Vec<City>,
    // Character-list capabilities. For example, 0x08 enables context menus and 0x40 adds a
    // sixth slot (masks::CHARACTER_LIST).
    #[br(try)]
    flags: Option<u32>,
    // Optional most recently used account slot. Signed so a negative sentinel stays distinct
    // from a valid slot.
    #[br(try)]
    last_slot: Option<i16>,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyIncoming {
    slot_count: u8,
    #[br(count = slot_count)]
    slots: Vec<Slot>,
    city_count: u8,
    // Before 7.0.13.0 each city record ends after two 31-byte strings.
    #[br(count = city_count)]
    cities: Vec<LegacyCity>,
    // Optional character-list mask at the end of the legacy city table.
    #[br(try)]
    flags: Option<u32>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Slot {
    // An empty name leaves a hole in the account roster. Slot indices must stay stable.
    name: FixedString<30>,
    // Legacy password buffer, cleared before display even on a failed decode.
    reserved: FixedString<30>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct City {
    // Starting location token echoed when creating a character.
    index: u8,
    name: FixedString<32>,
    building: FixedString<32>,
    // Start point on the specified map. Each coordinate, including elevation, is a signed
    // 32-bit value here.
    x: i32,
    y: i32,
    z: i32,
    // Facet ID, for example 0 for Felucca and 1 for Trammel.
    map: u32,
    // Cliloc number for the city description in the client language.
    description: u32,
    reserved: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyCity {
    // Legacy location token. The shard supplies the coordinates for this format.
    index: u8,
    name: FixedString<31>,
    building: FixedString<31>,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PLAY_CHARACTER)]
#[opcode(U8(Opcode::PLAY_CHARACTER))]
#[bw(big)]
struct Outgoing {
    // ClassicUO writes 0xEDEDEDED before the name in PLAY_CHARACTER. ServUO skips these four
    // bytes.
    marker: u32,
    name: FixedString<30>,
    reserved: u16,
    // Advertised expansion mask for this client version. The incoming character-list mask
    // uses different bit assignments.
    #[serde(serialize_with = "masks::client")]
    client_flags: u32,
    #[serde(flatten)]
    skip: Skip<24>,
    // Zero-based account character slot. Empty names still occupy a slot.
    slot: u32,
    // Four IPv4 octets in network order.
    #[serde(serialize_with = "ipv4")]
    client_ip: u32,
}

pub(super) fn client_flags(version: [u8; 4]) -> u32 {
    // Client expansion flags from Renaissance through Stygian Abyss.
    let releases = [
        [2, 0, 0, 0],
        [3, 0, 0, 0],
        [3, 0, 8, 0],
        [3, 0, 8, b'z'],
        [4, 0, 5, b'a'],
        [6, 0, 14, 4],
    ];
    (1 << releases.partition_point(|v| *v <= version)) - 1
}

pub(super) fn read_list(
    packet: &mut Packet,
    version: [u8; 4],
) -> anyhow::Result<(Vec<Slot>, Option<u8>)> {
    // Each 0xA9 slot has a 30-byte name and a 30-byte legacy password.
    // Clear the latter before decoding since even malformed packets reach the log.
    if let Some((&mut count, slots)) = packet.content.body.split_first_mut() {
        for slot in slots.chunks_mut(60).take(count.into()) {
            if let Some(password) = slot.get_mut(30..) {
                password.fill(0);
            }
        }
    }

    if version >= [7, 0, 13, 0] {
        let list = Incoming::unpack(packet)?;
        Ok((list.slots, list.cities.first().map(|city| city.index)))
    } else {
        let list = LegacyIncoming::unpack(packet)?;
        Ok((list.slots, list.cities.first().map(|city| city.index)))
    }
}

pub(super) enum Mode {
    Preview,
    Select,
    Repeat,
}

pub(super) struct Handler(pub(super) Mode);

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        if matches!(self.0, Mode::Preview) {
            return super::super::preview(packet, context).await;
        }
        let stop = |reason: &str| {
            vec![
                message(MsgType::Error, reason.into()),
                HandlerOutput::Requests(vec![Request::Drop(super::super::PLUGIN_LABEL)]),
            ]
        };

        let config = Config::shared(&*context.read().await)?.clone();
        let Ok((slots, city)) = read_list(packet, config.game.version) else {
            return Ok(stop("Invalid character list. Check the UO client version"));
        };
        Inspector::annotate_incoming(&context, packet, &config).await?;

        if matches!(self.0, Mode::Repeat) {
            return Ok(vec![]);
        }

        if config.common.create_character_if_empty
            && !slots.is_empty()
            && slots.iter().all(|slot| slot.name.text().is_empty())
        {
            let Some(city) = city else {
                return Ok(stop("No starting city available"));
            };
            return super::create_character::create(&config, city);
        }

        // A shard may return holes. Send the original slot, not the menu index.
        let choices = slots
            .into_iter()
            .enumerate()
            .filter(|(_, slot)| !slot.name.text().is_empty())
            .map(|(index, slot)| (slot.name.text().into_owned(), (index as u32, slot.name)))
            .collect();

        let flags = client_flags(config.game.version);
        let ip = config.game.my_ip;

        select(
            super::super::PLUGIN_LABEL,
            "character",
            &config.autoselect.character_name,
            choices,
            move |(slot, name)| {
                let selected_name = name.text().into_owned();
                let packet = Outgoing {
                    marker: super::super::CHARACTER_MARKER,
                    name,
                    reserved: 0,
                    client_flags: flags,
                    skip: Skip::default(),
                    slot,
                    client_ip: ip.into(),
                }
                .pack()?;

                let select = Request::SetContext(Some(Box::new(move |ctx| {
                    if let Some(inspector) = ctx.get_mut::<Inspector>() {
                        inspector.select_character(selected_name);
                    }
                })));

                Ok(vec![
                    HandlerOutput::Requests(vec![select]),
                    packets(vec![packet]),
                ])
            },
        )
    }
}
