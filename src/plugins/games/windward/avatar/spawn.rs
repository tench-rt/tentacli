use anyhow::Result;
use serde_json::Value;

use super::{
    ready,
    types::{Point, find_dock},
};
use crate::client::prelude::*;
use crate::plugins::games::windward::{
    calls,
    config::Mode,
    connection::{Live, Phase},
    objects::{Key, World},
    player,
    zone::MAP,
};

// Only the initial player join is automatic. Possession comes from
// WWServer's ResponseCreate. A ship destroyed later stays destroyed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Spawn {
    #[default]
    Idle,
    WaitingForZone,
    CreatingPlayer {
        faction: i32,
    },
    WaitingForHost {
        avatar: u32,
        faction: i32,
    },
    CreatingShip,
    Afloat,
    Spectating,
}

fn info(text: impl Into<String>) -> HandlerOutput {
    HandlerOutput::Messages(vec![Message {
        msg_type: MsgType::Info,
        text: text.into(),
    }])
}

fn spectate(world: &mut World, local: i32, reason: &str) -> Result<Vec<HandlerOutput>> {
    let mut packets = vec![];
    // Cancel a pending grant if rules change after the avatar has joined.
    // WWServer disconnects clients sending saved calls to a locked channel.
    if let Spawn::WaitingForHost { avatar, .. } = world.spawn
        && world.avatars.get(&avatar) == Some(&local)
        && world
            .channel
            .and_then(|id| world.card(Key::Zone(id)))
            .is_some_and(|zone| zone["locked"] != 1)
    {
        packets.push(ready::request(avatar, false)?);
    }
    packets.push(player::profile(local, None)?);
    world.spectate(local);
    Ok(vec![
        HandlerOutput::Packets(packets),
        info(format!("Windward: {reason}. Staying in spectator mode.")),
    ])
}

fn launch(
    world: &mut World,
    avatar: u32,
    faction: i32,
    point: Point,
) -> Result<Vec<HandlerOutput>> {
    // GamePlayer.Respawn clears its saved readiness before GameShip.Create.
    let packets = vec![
        ready::request(avatar, false)?,
        calls::request_ship(point.position, point.yaw, faction)?,
    ];
    world.spawn = Spawn::CreatingShip;
    Ok(vec![HandlerOutput::Packets(packets)])
}

fn restriction(world: &World, zone: &Value) -> Option<&'static str> {
    if world.channel == Some(MAP) {
        return Some("the world map has no ships");
    }
    // GameConfig.OnOptions reads the world's ships flag, then applies
    // the server's playerShips override even if the two values disagree.
    if world.server_ships.or(world.map_ships) == Some(false) {
        // GamePlayer.Load expects a server-owned character and vault when
        // playerShips is disabled. A fresh client profile cannot replace them.
        return Some("this server requires saved characters");
    }
    if zone["locked"] == 1 {
        return Some("the channel is locked");
    }
    if zone["no_respawn"] == true {
        return Some("respawning is disabled");
    }
    if zone["level"]
        .as_str()
        .is_some_and(|level| level != "3. Procedural")
        || zone["lock_teams"] == true
        || zone["region"]["region_type"]
            .as_i64()
            .is_some_and(|id| id != 0)
        || zone["region_type"].as_i64().is_some_and(|id| id != 0)
    {
        return Some("player mode supports ordinary world zones");
    }
    None
}

pub(crate) fn advance(ctx: &mut CtxMap) -> Result<Vec<HandlerOutput>> {
    let requested = match ctx.get::<Live>() {
        Some(live) if live.config.mode == Mode::Player && live.phase == Phase::Ready => {
            Some(live.config.faction)
        }
        Some(_) => return Ok(vec![]),
        None => None,
    };
    let Some(world) = ctx.get_mut::<World>() else {
        return Ok(vec![]);
    };
    let before = world.spawn;
    let out = advance_player(world, requested)?;
    // A host transfer can cause a local role change after the incoming
    // packet was observed. There may be no further traffic in this zone.
    if before != Spawn::Spectating && world.spawn == Spawn::Spectating {
        crate::client::plugin::notify_observer(super::super::PLUGIN_LABEL, ctx);
    }
    Ok(out)
}

fn advance_player(world: &mut World, requested: Option<i32>) -> Result<Vec<HandlerOutput>> {
    let (Some(local), Some(channel)) = (world.local, world.channel) else {
        return Ok(vec![]);
    };
    if requested.is_none() && (world.captain.is_none() || world.card(Key::Player(local)).is_none())
    {
        return Ok(vec![]);
    }
    if matches!(
        world.spawn,
        Spawn::Spectating | Spawn::CreatingShip | Spawn::Afloat
    ) {
        return Ok(vec![]);
    }
    let Some(zone) = world.card(Key::Zone(channel)) else {
        return Ok(vec![]);
    };
    if let Some(reason) = restriction(world, zone) {
        let out = if requested.is_some() {
            spectate(world, local, reason)?
        } else {
            // A late restriction also applies when the capture excludes
            // the outgoing profile. Never regenerate requests in replay.
            world.spectate(local);
            vec![]
        };
        return Ok(out);
    }
    let Some(faction) = requested else {
        return Ok(vec![]);
    };
    if zone["level"].is_null() {
        return Ok(vec![]);
    }
    let Some(host) = world.host else {
        return Ok(vec![]);
    };
    if zone["terrain_ready"] != true {
        if host == local {
            return spectate(
                world,
                local,
                "the zone has no saved terrain and needs a game host",
            );
        }
        if world.spawn == Spawn::Idle {
            world.spawn = Spawn::WaitingForZone;
            return Ok(vec![info(
                "Windward: waiting for the host to finish zone setup.",
            )]);
        }
        return Ok(vec![]);
    }

    match world.spawn {
        Spawn::Idle | Spawn::WaitingForZone => {
            // A remote game host can assign open water. As the local host
            // we only know friendly docks, and must never switch teams.
            if host == local && find_dock(world, faction).is_none() {
                return spectate(world, local, "no free friendly dock in the saved zone");
            }
            // GameWorld.seed returns this default before the first OnSync.
            let seed = world.seed.unwrap_or(123456789);
            let packets = vec![
                player::profile(local, Some((seed, faction)))?,
                calls::request_player()?,
            ];
            world.spawn = Spawn::CreatingPlayer { faction };
            Ok(vec![HandlerOutput::Packets(packets)])
        }
        Spawn::WaitingForHost { avatar, faction }
            if host == local && world.avatars.get(&avatar) == Some(&local) =>
        {
            local_spawn(world, local, avatar, faction)
        }
        _ => Ok(vec![]),
    }
}

pub(crate) fn created(ctx: &mut CtxMap, avatar: u32) -> Result<Vec<HandlerOutput>> {
    let Some(world) = ctx.get_mut::<World>() else {
        return Ok(vec![]);
    };
    let Spawn::CreatingPlayer { faction } = world.spawn else {
        return Ok(vec![]);
    };
    // Only the fresh RESPONSE_CREATE for our own Prefabs/Player grants us
    // an avatar UID. TCP player IDs and older roster entries are unrelated.
    if avatar == 0
        || world
            .avatars
            .get(&avatar)
            .is_none_or(|id| Some(*id) != world.local)
    {
        return Ok(vec![]);
    }
    world.spawn = Spawn::WaitingForHost { avatar, faction };
    let mut out = vec![HandlerOutput::Packets(vec![ready::request(avatar, true)?])];
    if world.host != world.local {
        out.push(info(
            "Windward: waiting for the zone host to assign a spawn point.",
        ));
    }
    out.extend(advance(ctx)?);
    Ok(out)
}

fn local_spawn(
    world: &mut World,
    local: i32,
    avatar: u32,
    faction: i32,
) -> Result<Vec<HandlerOutput>> {
    match find_dock(world, faction) {
        Some(point) => launch(world, avatar, faction, point),
        None => spectate(world, local, "no free friendly dock in the saved zone"),
    }
}

pub(super) fn granted(
    ctx: &mut CtxMap,
    sender: i32,
    uid: u32,
    point: Point,
) -> Result<Vec<HandlerOutput>> {
    if !ctx
        .get::<Live>()
        .is_some_and(|live| live.phase == Phase::Ready && live.config.mode == Mode::Player)
    {
        return Ok(vec![]);
    }
    let Some(world) = ctx.get_mut::<World>() else {
        return Ok(vec![]);
    };
    let Spawn::WaitingForHost { avatar, faction } = world.spawn else {
        return Ok(vec![]);
    };
    if sender <= 0
        || world.host != Some(sender)
        || world.local == Some(sender)
        || uid != avatar
        || world.avatars.get(&uid) != world.local.as_ref()
        || !point.finite()
    {
        return Ok(vec![]);
    }
    launch(world, avatar, faction, point)
}
