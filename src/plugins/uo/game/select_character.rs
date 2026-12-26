use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::plugins::uo::config::Config;
use crate::plugins::uo::fields::{FixedString, Skip, ipv4};
use crate::plugins::uo::inspection::Inspector;
use crate::plugins::uo::inspection::masks;
use crate::plugins::uo::network::packets;
use crate::plugins::uo::opcodes::Opcode;
use crate::plugins::uo::{message, select};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    slot_count: u8,
    #[br(count = slot_count)]
    slots: Vec<Slot>,
    city_count: u8,
    #[br(count = city_count)]
    cities: Vec<City>,
    #[br(try)]
    flags: Option<u32>,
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
    #[br(count = city_count)]
    cities: Vec<LegacyCity>,
    #[br(try)]
    flags: Option<u32>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Slot {
    name: FixedString<30>,
    reserved: FixedString<30>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct City {
    index: u8,
    name: FixedString<32>,
    building: FixedString<32>,
    x: i32,
    y: i32,
    z: i32,
    map: u32,
    description: u32,
    reserved: u32,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct LegacyCity {
    index: u8,
    name: FixedString<31>,
    building: FixedString<31>,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(PLAY_CHARACTER)]
#[opcode(U8(Opcode::PLAY_CHARACTER))]
#[bw(big)]
struct Outgoing {
    marker: u32,
    name: FixedString<30>,
    reserved: u16,
    #[serde(serialize_with = "masks::client")]
    client_flags: u32,
    #[serde(flatten)]
    skip: Skip<24>,
    slot: u32,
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

pub struct Handler {
    pub select: bool,
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let stop = |reason: &str| {
            vec![
                message(MsgType::Error, reason.into()),
                HandlerOutput::Requests(vec![Request::Drop(super::PLUGIN_LABEL)]),
            ]
        };

        let (config, slots, city) = {
            let ctx = context.read().await;
            let config = Config::shared(&ctx)?.clone();

            let Ok((slots, city)) = read_list(packet, config.game.version) else {
                return Ok(stop("Invalid character list. Check the UO client version"));
            };

            Inspector::annotate_incoming(&ctx, packet, &config)?;
            (config, slots, city)
        };

        if !self.select {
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
            super::PLUGIN_LABEL,
            "character",
            &config.autoselect.character_name,
            choices,
            move |(slot, name)| {
                let selected_name = name.text().into_owned();
                let packet = Outgoing {
                    marker: super::CHARACTER_MARKER,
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
