use std::sync::Arc;

use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use super::types::{Channel, MAP, channel_info};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    config::Mode,
    connection::{Live, Phase, reject},
    fields::Text,
    objects,
    opcodes::Opcode,
};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // GameWorld.UpdateWorldData reads every advertised channel, including
    // the special map. Locally bound the count before allocating the list.
    #[br(assert((0..=65535).contains(&count)))]
    count: i32,
    #[br(count=count)]
    channels: Vec<Channel>,
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_CHANNEL_LIST)]
#[opcode(U8(Opcode::REQUEST_CHANNEL_LIST))]
#[bw(little)]
struct Directory;

pub(crate) fn request_list() -> anyhow::Result<Packet> {
    Directory.pack()
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(REQUEST_JOIN_CHANNEL)]
#[opcode(U8(Opcode::REQUEST_JOIN_CHANNEL))]
#[bw(little)]
struct Join {
    channel_id: i32,
    build_marker: Text,
    level: Text,
    persistent: u8,
    limit: u16,
}

fn join(channel: Channel) -> anyhow::Result<Vec<HandlerOutput>> {
    // RequestJoinChannel can CREATE a channel if the ID is absent. Only
    // request IDs from the server directory and preserve its level settings.
    let packet = Join {
        channel_id: channel.channel_id,
        // GlobalManager.OnNetworkConnect uses this literal for the map,
        // independently of GameConfig.version and the network version.
        build_marker: Text(
            if channel.channel_id == MAP {
                "1508310"
            } else {
                ""
            }
            .into(),
        ),
        level: channel.level,
        persistent: channel.persistent,
        limit: channel.limit,
    }
    .pack()?;
    Ok(vec![HandlerOutput::Packets(vec![packet])])
}

fn select(channel: Channel, on_map: bool) -> anyhow::Result<Vec<HandlerOutput>> {
    if on_map && channel.channel_id == MAP {
        // Joining the current channel is a no-op on WWServer. Waiting for
        // another RESPONSE_JOIN_CHANNEL here would hang initialization.
        return Ok(vec![HandlerOutput::Requests(vec![
            Request::SetContext(Some(Box::new(|ctx| {
                if let Some(live) = ctx.get_mut::<Live>() {
                    live.phase = Phase::Ready;
                }
            }))),
            Request::Ready,
        ])]);
    }
    join(channel)
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context.clone(), |world, row| {
            if let Some(rows) = row["channels"].as_array_mut() {
                for (entry, channel) in rows.iter_mut().zip(&incoming.channels) {
                    channel_info(entry);
                    world.zone(channel.channel_id, entry);
                }
            }
        })
        .await?;

        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        if !matches!(live.phase, Phase::Directory | Phase::Zones) {
            return Ok(vec![]);
        }
        let on_map = live.phase == Phase::Zones;
        let mut channels: Vec<_> = incoming
            .channels
            .into_iter()
            .filter(Channel::available)
            .collect();
        if !on_map && let Some(index) = channels.iter().position(|c| c.channel_id == MAP) {
            live.phase = Phase::Map;
            return join(channels.swap_remove(index));
        }
        if live.config.mode == Mode::Player {
            channels.retain(|channel| channel.channel_id != MAP);
            // A new server may advertise only the map. We already joined
            // it and can observe it without creating an empty channel.
            if on_map && channels.is_empty() && live.config.zone.is_none() {
                return super::joined::finish(&mut ctx);
            }
        }
        if channels.is_empty() {
            return Ok(reject("no open Windward zones"));
        }
        live.phase = Phase::Entering;
        if let Some(id) = live.config.zone {
            let Some(channel) = channels.into_iter().find(|c| c.channel_id == id) else {
                return Ok(reject(&format!("zone {id} is missing, full or protected")));
            };
            return select(channel, on_map);
        }

        // Active regions first. In an empty one TNet assigns the first
        // connection as host. Tentacli does not simulate the world.
        channels.sort_by_key(|c| (c.channel_id == MAP, c.population == 0, c.channel_id));
        let labels = channels
            .iter()
            .map(|c| {
                if c.channel_id == MAP {
                    return format!("World map ({MAP})");
                }
                let presence = if c.population == 0 {
                    "empty, saved state".to_owned()
                } else {
                    format!("{}/{} players", c.population, c.limit)
                };
                format!("Zone {} · {} · {}", c.channel_id, c.level.0, presence)
            })
            .collect();
        let choose = move |indices: Vec<usize>| {
            let Some(channel) = indices.first().and_then(|&i| channels.into_iter().nth(i)) else {
                return Ok(reject("invalid zone selection"));
            };
            select(channel, on_map)
        };
        Ok(vec![HandlerOutput::Requests(vec![Request::InitChoice(
            ChoiceItems(Arc::new(labels)),
            Some(Box::new(choose)),
        )])])
    }
}
