use anyhow::Result;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{Spawn, types::find_dock};
use crate::plugins::games::windward::{
    config::Mode,
    connection::Phase,
    fixtures::*,
    objects::{Key, World},
    opcodes::Method,
    *,
};

const CONFIG: &str = "[connection]\nhost='127.0.0.1:5127'\nname='Captain'\n";

#[test]
fn windward_player_is_explicit_and_requires_a_playable_faction() -> Result<()> {
    let parse = |extra: &str| ConfigParser::parse_from_string::<Config>(format!("{CONFIG}{extra}"));
    let old = parse("")?;
    assert_eq!(old.connection.mode, Mode::Spectator);
    assert_eq!(parse("mode='player'")?.connection.faction, 1);
    let player = parse("mode='player'\nfaction=4")?;
    assert_eq!(player.connection.mode, Mode::Player);
    assert_eq!(player.connection.faction, 4);
    player.validate()?;
    assert!(parse("mode='ship'").is_err());
    for id in [-1, 0, 7, 8] {
        assert!(
            parse(&format!("mode='player'\nfaction={id}"))?
                .validate()
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn windward_launch_options_override_only_the_selected_settings() -> Result<()> {
    let profile: Config =
        ConfigParser::parse_from_string(format!("{CONFIG}mode='spectator'\nfaction=4"))?;
    let mut options = config::LaunchOptions::default();
    assert!(options.set_mode("crew").is_err());
    assert!(options.set_faction("7").is_err());
    options.set_mode("player")?;
    let mut first = profile.connection.clone();
    options.apply(&mut first);
    assert_eq!(first.mode, Mode::Player);
    assert_eq!(first.faction, 4);
    options.set_faction("1")?;
    assert!(options.set_mode("spectator").is_err());
    assert!(options.set_faction("2").is_err());
    let mut next = profile.connection.clone();
    options.apply(&mut next);
    assert_eq!(next.faction, 1);
    assert_eq!(profile.connection.mode, Mode::Spectator);
    assert_eq!(profile.connection.faction, 4);
    Ok(())
}

#[test]
fn windward_large_docks_use_the_rotated_spawn_child_and_skip_occupied_water() {
    let mut world = World::default();
    let mut town = json!({
        "prefab":"Towns/Asian", "faction_id":3, "town_size":8,
        "x":10, "z":30, "dock_yaw":90
    });
    world.update(Key::Entity(1), "Town", "Bay".into(), &mut town);
    let point = find_dock(&world, 3).unwrap();
    assert_eq!(point.yaw, 90.);
    assert!((point.position[0] - 16.45).abs() < 0.001);
    assert!((point.position[2] - 28.55).abs() < 0.001);
    assert!(find_dock(&world, 1).is_none());
    let mut ship = json!({"x":15, "z":30});
    world.update(Key::Entity(2), "Ship", "Harbor".into(), &mut ship);
    assert!(find_dock(&world, 3).is_none());
    world.remove(Key::Entity(2), &mut json!({}), true);
    assert!(find_dock(&world, 3).is_some());
    town["prefab"] = "Towns/Modded".into();
    world.update(Key::Entity(1), "Town", "Bay".into(), &mut town);
    assert!(find_dock(&world, 3).is_none());
}

async fn session(mode: Mode) -> Result<SharedContext> {
    let mut config: Config = ConfigParser::parse_from_string(CONFIG.into())?;
    config.connection.mode = mode;
    let ctx = SharedContext::default();
    let (queue, _) = mpsc::channel(1);
    let mut live = Live::new(config.connection, queue, CancellationToken::new());
    live.phase = Phase::Entering;
    let mut state = ctx.write().await;
    state.insert(live);
    let world = state.entry::<World>().or_default();
    world.local = Some(2);
    world.captain = (mode == Mode::Player).then(|| "Captain".into());
    world.seed = Some(419);
    drop(state);
    Ok(ctx)
}

async fn receive(ctx: &SharedContext, mut wire: Vec<u8>) -> Result<Vec<Packet>> {
    let mut p = PacketReader.read(&mut wire, &*ctx.read().await)?;
    let mut sent = vec![];
    for mut processor in Processors.get_processors() {
        for output in processor
            .process(&mut p, ctx.clone())
            .await?
            .unwrap_or_default()
        {
            if let HandlerOutput::Packets(batch) = output {
                sent.extend(batch);
            }
        }
    }
    Ok(sent)
}

async fn terrain(ctx: &SharedContext, zone: i32, host: i32) -> Result<()> {
    let mut scene = vec![];
    text(&mut scene, "3. Procedural");
    for packet in [
        roster(zone),
        frame(Opcode::RESPONSE_SET_HOST, &host.to_le_bytes()),
        frame(Opcode::RESPONSE_LOAD_LEVEL, &scene),
        town(81, "Northport"),
        frame(Opcode::FORWARD_TO_ALL_SAVED, &remote(2, Method::READY, 0)),
    ] {
        assert!(receive(ctx, packet).await?.is_empty());
    }
    Ok(())
}

fn joined() -> Vec<u8> {
    frame(Opcode::RESPONSE_JOIN_CHANNEL, &[1])
}

fn restriction(name: &str) -> Vec<u8> {
    // GameZone.OnSetData's tagged state contains a single boolean child.
    let mut state = remote(2, Method::OBJECT_DATA, 1);
    state.push(14);
    text(&mut state, "Zone");
    state.extend([0, 1]);
    text(&mut state, name);
    state.extend([1, 1, 0]);
    frame(Opcode::FORWARD_TO_ALL_SAVED, &state)
}

fn spectator_sync(packets: &[Packet]) {
    assert_eq!(packets.len(), 1);
    assert!(matches!(
        packets[0].metadata.opcode,
        PacketOpcode::U8(Opcode::SYNC_PLAYER_DATA)
    ));
    assert_eq!(packets[0].content.body, &spectator(2, true)[5..]);
}

#[tokio::test]
async fn windward_spectator_and_replay_never_request_a_ship() -> Result<()> {
    for ctx in [session(Mode::Spectator).await?, SharedContext::default()] {
        terrain(&ctx, 1075, 1).await?;
        for input in [
            joined(),
            avatar(903, 2),
            ready(903, true),
            respawn(1, 903, 12.5),
        ] {
            assert!(receive(&ctx, input).await?.is_empty());
        }
    }
    Ok(())
}

#[tokio::test]
async fn windward_protected_zones_switch_to_spectator_before_any_creation() -> Result<()> {
    let mut option = vec![];
    text(&mut option, "playerShips");
    option.extend([1, 0, 0]); // Single bare DataNode with value false.
    for rule in [
        restriction("noRespawn"),
        restriction("lockTeams"),
        frame(Opcode::RESPONSE_LOCK_CHANNEL, &[1]),
        frame(Opcode::RESPONSE_SET_SERVER_OPTION, &option),
    ] {
        let ctx = session(Mode::Player).await?;
        terrain(&ctx, 1075, 2).await?;
        assert!(receive(&ctx, rule).await?.is_empty());
        spectator_sync(&receive(&ctx, joined()).await?);
        assert!(receive(&ctx, respawn(1, 81, 3.)).await?.is_empty());
        assert_eq!(
            ctx.read().await.get::<World>().unwrap().spawn,
            Spawn::Spectating
        );
    }
    Ok(())
}

#[tokio::test]
async fn windward_missing_faction_uses_red_even_when_the_zone_has_only_blue_towns() -> Result<()> {
    let ctx = session(Mode::Player).await?;
    terrain(&ctx, 1075, 1).await?;
    receive(&ctx, ownership(81, 3)).await?;
    let initial = receive(&ctx, joined()).await?;
    let profile: Value = serde_json::from_str(&initial[0].content.json)?;
    assert_eq!(profile["data"]["character"]["faction"], 1);
    receive(&ctx, avatar(901, 2)).await?;
    let launch = receive(&ctx, respawn(1, 901, 12.5)).await?;
    let ship: Value = serde_json::from_str(&launch[1].content.json)?;
    assert_eq!(ship["arguments"]["faction_id"], 1);
    terrain(&ctx, 1076, 2).await?;
    receive(&ctx, ownership(81, 3)).await?;
    spectator_sync(&receive(&ctx, joined()).await?);
    Ok(())
}

#[tokio::test]
async fn windward_explicit_faction_and_server_ship_options_take_precedence() -> Result<()> {
    let ctx = session(Mode::Player).await?;
    // OnOptions carries the map's default. The WWServer option can override
    // that default, and the explicit team can differ from the local town.
    receive(&ctx, roster(10000)).await?;
    let mut map = remote(1, Method::OPTIONS, 1);
    map.push(14);
    text(&mut map, "Options");
    map.extend([0, 1]);
    text(&mut map, "ships");
    map.extend([1, 0, 0]);
    receive(&ctx, frame(Opcode::FORWARD_TO_ALL_SAVED, &map)).await?;
    assert_eq!(
        ctx.read().await.get::<World>().unwrap().map_ships,
        Some(false)
    );
    let mut server = vec![];
    text(&mut server, "playerShips");
    server.extend([1, 1, 0]);
    receive(&ctx, frame(Opcode::RESPONSE_SET_SERVER_OPTION, &server)).await?;
    ctx.write().await.get_mut::<Live>().unwrap().config.faction = 3;
    terrain(&ctx, 1075, 1).await?;
    let requests = receive(&ctx, joined()).await?;
    let profile: Value = serde_json::from_str(&requests[0].content.json)?;
    assert_eq!(profile["data"]["character"]["faction"], 3);
    receive(&ctx, avatar(901, 2)).await?;
    let approved = receive(&ctx, respawn(1, 901, 12.5)).await?;
    let create: Value = serde_json::from_str(&approved[1].content.json)?;
    assert_eq!(create["arguments"]["faction_id"], 3);
    // Alone in the same kind of channel there is no friendly dock.
    terrain(&ctx, 1076, 2).await?;
    spectator_sync(&receive(&ctx, joined()).await?);
    Ok(())
}

#[tokio::test]
async fn windward_no_respawn_affects_only_pending_captains_live_and_in_replay() -> Result<()> {
    for afloat in [false, true] {
        let mut cards = Vec::new();
        for replay in [false, true] {
            let ctx = session(Mode::Player).await?;
            if replay {
                ctx.write().await.remove::<Live>();
            }
            terrain(&ctx, 1075, 1).await?;
            receive(&ctx, joined()).await?;
            receive(&ctx, avatar(901, 2)).await?;
            if afloat {
                receive(&ctx, respawn(1, 901, 12.5)).await?;
                receive(&ctx, ship(902, 2)).await?;
            }
            let sent = receive(&ctx, restriction("noRespawn")).await?;
            if replay || afloat {
                assert!(sent.is_empty());
            } else {
                spectator_sync(&sent[1..]);
            }
            let state = ctx.read().await;
            let card = state.get::<World>().unwrap().card(Key::Player(2)).unwrap();
            assert_eq!(card["observer"], !afloat);
            cards.push(card.clone());
        }
        assert_eq!(cards[0], cards[1]);
    }
    Ok(())
}

#[tokio::test]
async fn windward_host_fallback_notifies_once_for_the_local_captain() -> Result<()> {
    for replay in [false, true] {
        let ctx = session(Mode::Player).await?;
        if replay {
            ctx.write().await.remove::<Live>();
        }
        terrain(&ctx, 1075, 1).await?;
        receive(&ctx, joined()).await?;
        receive(&ctx, avatar(901, 2)).await?;
        receive(&ctx, ownership(81, 3)).await?;

        // The host update is recorded before the local switch. The second
        // snapshot must reach the observer even if the zone goes quiet.
        let (tx, rx) = std::sync::mpsc::channel();
        ctx.write()
            .await
            .insert::<crate::client::plugin::ContextObserver>(Box::new(move |_, state| {
                let card = state.get::<World>().unwrap().card(Key::Player(2)).unwrap();
                tx.send(card["observer"].as_bool().unwrap()).unwrap();
            }));
        let sent = receive(&ctx, frame(Opcode::RESPONSE_SET_HOST, &2i32.to_le_bytes())).await?;
        if replay {
            assert!(sent.is_empty());
            let mut state = ctx.write().await;
            let processor = player::PlayerProcessor;
            processor.replay_outgoing(&mut player::profile(1, None)?, &mut state)?;
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), [false]);
            for _ in 0..2 {
                processor.replay_outgoing(&mut player::profile(2, None)?, &mut state)?;
            }
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), [true]);
        } else {
            spectator_sync(&sent[1..]);
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), [false, true]);
        }
    }
    Ok(())
}

#[tokio::test]
async fn windward_locked_pending_avatar_does_not_send_a_saved_call() -> Result<()> {
    let ctx = session(Mode::Player).await?;
    terrain(&ctx, 1075, 1).await?;
    receive(&ctx, joined()).await?;
    receive(&ctx, avatar(901, 2)).await?;
    let packets = receive(&ctx, frame(Opcode::RESPONSE_LOCK_CHANNEL, &[1])).await?;
    spectator_sync(&packets);
    assert!(receive(&ctx, respawn(1, 901, 5.)).await?.is_empty());
    let state = ctx.read().await;
    let captain = state.get::<World>().unwrap().card(Key::Player(2)).unwrap();
    assert_eq!(captain["observer"], true);
    assert!(captain["ship"].is_null());
    Ok(())
}

#[tokio::test]
async fn windward_host_transfer_and_channel_change_use_only_the_new_avatar() -> Result<()> {
    let ctx = session(Mode::Player).await?;
    terrain(&ctx, 1075, 1).await?;
    let initial = receive(&ctx, joined()).await?;
    assert_eq!(initial.len(), 2);
    let row: Value = serde_json::from_str(&initial[0].content.json)?;
    assert_eq!(row["data"]["character"]["seed"], "419");
    assert!(receive(&ctx, avatar(901, 1)).await?.is_empty());
    let waiting = receive(&ctx, avatar(902, 2)).await?;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].content.body, &ready(902, true)[5..]);
    assert!(receive(&ctx, avatar(902, 2)).await?.is_empty());
    let local = frame(Opcode::RESPONSE_SET_HOST, &2i32.to_le_bytes());
    let launch = receive(&ctx, local.clone()).await?;
    assert_eq!(launch.len(), 2);
    assert_eq!(launch[0].content.body, &ready(902, false)[5..]);
    assert!(matches!(
        launch[1].metadata.opcode,
        PacketOpcode::U8(Opcode::REQUEST_CREATE)
    ));
    assert!(receive(&ctx, local).await?.is_empty());
    assert!(receive(&ctx, respawn(1, 902, 3.)).await?.is_empty());
    receive(&ctx, ship(903, 2)).await?;
    receive(&ctx, destroy(&[903])).await?;
    assert!(receive(&ctx, respawn(1, 902, 4.)).await?.is_empty());

    receive(&ctx, frame(Opcode::RESPONSE_LEAVE_CHANNEL, &[])).await?;
    terrain(&ctx, 1076, 1).await?;
    assert_eq!(receive(&ctx, joined()).await?.len(), 2);
    assert_eq!(receive(&ctx, avatar(904, 2)).await?.len(), 1);
    assert!(receive(&ctx, respawn(1, 902, 3.)).await?.is_empty());
    let cancel = receive(&ctx, restriction("noRespawn")).await?;
    assert_eq!(cancel[0].content.body, &ready(904, false)[5..]);
    spectator_sync(&cancel[1..]);
    assert!(receive(&ctx, respawn(1, 904, 5.)).await?.is_empty());
    Ok(())
}
