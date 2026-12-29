use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use super::items;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Fields;
use crate::plugins::games::mindustry::objects;
use crate::plugins::games::mindustry::world::World;

// NetServer.writeStateSnapshot, v160.9. Wave time is in game ticks (60/s).
// The two seeds are unrelated to the item counts in the trailing core data.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct StateHeader {
    // Countdown to the next wave, in simulation ticks at 60 ticks per game second.
    wave_time: f32,
    // Wave number used by NetClient.stateSnapshot to detect a newly started wave.
    wave: i32,
    // Server count of remaining enemies. This can include units hidden by fog.
    enemies: i32,
    // Whether the host has paused the simulation.
    paused: u8,
    // Latch indicating the game has ended. The winner travels in a separate RPC.
    game_over: u8,
    // Campaign clock in seconds, independent of the current map tick.
    universe_seconds: i32,
    // Server update-rate sample, clamped to 255 and read unsigned by the client.
    tps: u8,
    // The next two longs restore GlobalVars.rand state for logic scripts.
    seed0: i64,
    seed1: i64,
    // Byte length of the core inventory payload, starting with the teams byte.
    core_bytes: u16,
    // One inventory per team with a core. Multiple cores on that team share stacks.
    teams: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let mut fields = Fields::new(&packet.content.body);
        let header = fields.record::<StateHeader>("")?;
        ensure!(
            usize::from(header.core_bytes) == fields.remaining() + 1,
            "Invalid Mindustry core length"
        );
        let ctx = context.read().await;
        let world = ctx.get::<World>().context("Missing Mindustry world")?;
        let mut teams = vec![];
        for i in 0..header.teams {
            let prefix = format!("cores/{i}/");
            let team = fields.field::<u8>(&format!("{prefix}team"))?;
            // Team's built-in IDs are assigned in game.Team's static initializer.
            let name = [
                "Derelict",
                "Sharded",
                "Crux",
                "Malis",
                "Green",
                "Blue",
                "Neoplastic",
            ]
            .get(usize::from(team))
            .map_or_else(|| format!("Team {team}"), |s| s.to_string());
            let mut row = json!({
                "team":team,"object_id":objects::team_id(team),"kind":"Team",
                "name":format!("{name} resources"),
                "items":items(&mut fields,&prefix,world)?,
            });
            row["items_count"] = row["items"].as_array().map_or(0, Vec::len).into();
            // NetServer.writeStateSnapshot sends the first core's ItemModule once per
            // team. CoreBuild shares it with the other cores, including in paused games.
            let ids: Vec<_> = world
                .cores
                .iter()
                .copied()
                .filter(|id| world.objects[id]["team"] == team)
                .collect();
            if !ids.is_empty() {
                row["building_id"] = json!(ids);
                row["building_kind"] = "Building".into();
            }
            objects::observe(world, &mut row);
            teams.push(row);
        }
        ensure!(fields.remaining() == 0, "Trailing Mindustry core bytes");
        let mut data = serde_json::to_value(&header)?;
        data["cores"] = json!(&teams);
        if world.wave != Some(header.wave) {
            data["wave_changed"] = true.into();
        }
        packet.set_offset_info(fields.offsets);
        packet.set_json(serialize_packet_json(&data)?);
        Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
            Some(Box::new(move |ctx| {
                if let Some(world) = ctx.get_mut::<World>() {
                    world.wave = Some(header.wave);
                    for team in teams {
                        objects::apply(world, &team);
                        for id in team["building_id"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_u64)
                        {
                            if let Some(core) = world.objects.get_mut(&id)
                                && (core["items"] != team["items"]
                                    || core["items_source"] != "STATE_SNAPSHOT")
                            {
                                core["items"] = team["items"].clone();
                                core["items_source"] = "STATE_SNAPSHOT".into();
                                core["items_count"] = team["items_count"].clone();
                            }
                        }
                    }
                }
            })),
        )])])
    }
}
