use super::*;
#[cfg(feature = "replay")]
use crate::plugins::games::windward::config::Mode;
use crate::plugins::games::windward::{PLUGIN_LABEL, Processors, WindwardPlugin, fixtures::*};
use crate::plugins::ui::tui::theme::MATCH_BG;
use crate::plugins::utils::session;

async fn viewer() -> anyhow::Result<(App, SharedContext)> {
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    Ok((app_with_context(ctx.clone()).await, ctx))
}

async fn feed(
    app: &mut App,
    ctx: &SharedContext,
    mut wire: Vec<u8>,
    replay: bool,
) -> anyhow::Result<()> {
    let mut packet = WindwardPlugin::default()
        .get_reader()
        .read(&mut wire, &*ctx.read().await)?;
    if replay {
        let (bytes, _) = session::incoming(&packet)?;
        packet = session::decode_incoming(&bytes)?;
    }
    for mut processor in Processors.get_processors() {
        processor.process(&mut packet, ctx.clone()).await?;
    }
    add_packet(app, PLUGIN_LABEL, packet).await;
    app.objects.tick();
    Ok(())
}

#[tokio::test]
async fn windward_spectator_activity_jumps_to_each_profile_flag() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, player(21, "Lookout"), replay).await?;
        input(&mut app, KeyCode::Char('a')).await;
        for (enabled, byte, change) in [
            (true, "01", "entered spectator mode"),
            (false, "00", "left spectator mode"),
        ] {
            feed(&mut app, &ctx, spectator(21, enabled), replay).await?;
            input(&mut app, KeyCode::End).await;
            let screen = draw(&mut app, 220, 38);
            assert!(
                screen.contains(change) && screen.contains("Lookout"),
                "{screen}"
            );
            assert_eq!(
                app.json_navigator.activity_path(),
                Some("data/children/0/value")
            );
            assert!(highlighted(&mut app, MATCH_BG).contains(byte));
        }
    }
    Ok(())
}

#[tokio::test]
async fn windward_avatar_grant_and_ship_creation_highlight_their_own_fields() -> anyhow::Result<()>
{
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        for packet in [
            player(2, "Skipper"),
            avatar(901, 2),
            town(81, "Northport"),
            ready(901, true),
        ] {
            feed(&mut app, &ctx, packet, replay).await?;
        }
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.json_navigator.activity_path(), Some("ready_to_respawn"));
        assert!(highlighted(&mut app, MATCH_BG).contains("01"));

        feed(&mut app, &ctx, respawn(1, 901, 12.5), replay).await?;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.json_navigator.activity_path(), Some("position/0"));
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("00004841")
        );
        // The name is derived from the creator. Only the ship UID is in
        // the creation itself, even though its card is named "Skipper".
        feed(&mut app, &ctx, ship(77, 2), replay).await?;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.json_navigator.activity_path(), Some("uid"));
        let selection = highlighted(&mut app, MATCH_BG)
            .to_ascii_uppercase()
            .replace(' ', "");
        assert!(selection.contains("4D000000"), "{selection:?}");
        let source = Processors.object_source().unwrap();
        let rows = (source.list)(&*ctx.read().await);
        for kind in ["Player", "Ship"] {
            assert_eq!(
                rows.iter()
                    .filter(|r| r.kind == kind && r.name == "Skipper")
                    .count(),
                1
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn windward_name_history_filter_and_hex_remain_on_the_pinned_ship() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, ship(77, 42), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 204, 36);
        assert!(list.contains("Sloop") && list.contains("Ship"), "{list}");
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, rename(77, "Seabird"), replay).await?;
        let card = draw(&mut app, 204, 36);
        assert!(card.contains("Seabird"), "{card}");
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 204, 36);
        assert!(
            changes.contains("Seabird") && changes.contains("name"),
            "{changes}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        let (label, id) = app.log_viewer.filter_target().unwrap();
        assert_eq!((label, id as u32), (PLUGIN_LABEL, 77));
        // A TNet player with the same wire number must not pass the ship filter.
        feed(&mut app, &ctx, player(77, "Skipper"), replay).await?;
        feed(&mut app, &ctx, movement(77, 16., true), replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(app.json_navigator.activity_path(), Some("x"));
        // Only the four bytes of 16.0f, skipping the sender, UID, array
        // count and float type. A movement sample from a saved RFC is shorter.
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("00008041")
        );
        for k in [KeyCode::Right, KeyCode::Esc, KeyCode::Esc] {
            input(&mut app, k).await;
        }
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        feed(&mut app, &ctx, destroy(&[77]), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let history = draw(&mut app, 204, 36);
        assert!(history.contains("Left view"), "{history}");
        feed(&mut app, &ctx, roster(1076), replay).await?;
        feed(&mut app, &ctx, town(77, "Stillwater"), replay).await?;
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 204, 36);
        assert!(list.contains("Stillwater"), "{list}");
        let source = Processors.object_source().unwrap();
        assert!((source.inspect)(&*ctx.read().await, id).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn windward_exclusions_distinguish_one_ship_from_its_type() -> anyhow::Result<()> {
    for replay in [false, true] {
        for (key, visible) in [('x', 2), ('X', 1)] {
            let (mut app, ctx) = viewer().await?;
            feed(&mut app, &ctx, ship(91, 4), replay).await?;
            feed(&mut app, &ctx, ship(92, 5), replay).await?;
            feed(&mut app, &ctx, town(93, "Northport"), replay).await?;
            for ch in ['a', 'o', key, 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), visible);
            let screen = draw(&mut app, 204, 36);
            assert!(screen.contains("Northport"), "{screen}");
            for ch in ['o', 'e', 'c', 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), 3);
        }
    }
    Ok(())
}

#[tokio::test]
async fn windward_saved_and_live_positions_expand_as_one_movement_group() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, ship(55, 4), replay).await?;
        feed(&mut app, &ctx, movement(55, 12., false), replay).await?;
        feed(&mut app, &ctx, movement(55, 16., true), replay).await?;
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        let summary = draw(&mut app, 204, 36);
        assert!(summary.contains("MOVEMENT ×2"), "{summary}");
        input(&mut app, KeyCode::Enter).await;
        let samples = draw(&mut app, 204, 36);
        assert!(
            samples.contains("(12.0, 24.0)") && samples.contains("(16.0, 24.0)"),
            "{samples}"
        );
    }
    Ok(())
}

#[cfg(feature = "replay")]
async fn check_ship(
    app: &mut App,
    id: u64,
    name: &str,
    rows: usize,
    field: &str,
) -> anyhow::Result<()> {
    input(app, KeyCode::Char('o')).await;
    for _ in 0..rows {
        if app
            .objects
            .selected()
            .is_some_and(|(_, selected, _)| selected == id)
        {
            break;
        }
        input(app, KeyCode::Down).await;
    }
    assert_eq!(app.objects.selected().unwrap().1, id);
    input(app, KeyCode::Enter).await;
    let card = draw(app, 210, 34);
    assert!(card.contains(name), "{card}");
    input(app, KeyCode::Char('f')).await;
    finish_search(app).await;
    assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, id)));
    input(app, KeyCode::Char('a')).await;
    input(app, KeyCode::End).await;
    let count = app.log_viewer.history.count(1);
    assert!(count >= if field == "x" { 2 } else { 1 });
    for _ in 0..count {
        if app.json_navigator.activity_path() == Some(field) {
            break;
        }
        input(app, KeyCode::Up).await;
    }
    assert_eq!(app.json_navigator.activity_path(), Some(field));
    assert!(!highlighted(app, MATCH_BG).trim().is_empty());
    for key in [KeyCode::Right, KeyCode::Esc, KeyCode::Esc] {
        input(app, key).await;
    }
    finish_search(app).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    Ok(())
}

// The saved channel must contain a named ship with a movement update.
// No Steam account, client save directory or public lobby is needed.
#[cfg(feature = "replay")]
#[tokio::test]
#[ignore = "set WINDWARD_TEST_ZONE and WINDWARD_TEST_PORT for a loopback WWServer"]
async fn windward_wwserver_live_and_recorded_tui() -> anyhow::Result<()> {
    wwserver_tui(Mode::Spectator).await
}

#[cfg(feature = "replay")]
#[tokio::test]
#[ignore = "set WINDWARD_TEST_ZONE and WINDWARD_TEST_PORT for a loopback WWServer with a free dock"]
async fn windward_wwserver_player_ship_live_and_recorded_tui() -> anyhow::Result<()> {
    wwserver_tui(Mode::Player).await
}

#[cfg(feature = "replay")]
async fn wwserver_tui(mode: Mode) -> anyhow::Result<()> {
    use crate::plugins::games::windward::config::{Config, Connection};
    use crate::plugins::utils::recording::{RecordTo, Recorder, Settings};
    use tokio::sync::mpsc;
    use tokio::time::{Duration, timeout};
    use tokio_util::sync::CancellationToken;

    let port = std::env::var("WINDWARD_TEST_PORT")?.parse::<u16>()?;
    let zone = std::env::var("WINDWARD_TEST_ZONE")?.parse::<i32>()?;
    let plugin = Arc::new(WindwardPlugin::new(Config {
        connection: Connection {
            host: format!("127.0.0.1:{port}"),
            name: "Tentacli".into(),
            zone: Some(zone),
            mode,
            faction: None,
        },
    })?);
    let cancel = CancellationToken::new();
    let _guard = cancel.clone().drop_guard();
    let (output, mut events) = async_broadcast::broadcast(2048);
    let (tx, rx) = mpsc::channel(16);
    let (packets, queue) = mpsc::channel(16);
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("live.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let ctx = SharedContext::default();
    ctx.write().await.insert(recorder.clone());
    let mut live = app_with_context(ctx.clone()).await;
    let profile = plugin.session_profile().unwrap();
    let mut target = PLUGIN_LABEL;
    let task = plugin.connect(rx, tx, packets, queue, output, cancel.clone(), ctx.clone());
    let mut ship = None;
    loop {
        let event = timeout(Duration::from_secs(8), events.recv()).await??;
        let mut complete = false;
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => {
                    for packet in batch {
                        if packet.metadata.packet_type != PacketType::Incoming {
                            continue;
                        }
                        if mode == Mode::Player {
                            if packet.metadata.packet_name.starts_with("RESPONSE_CREATE /") {
                                let row: Value = serde_json::from_str(&packet.content.json)?;
                                if row["kind"] == "Ship" && row["local"] == true {
                                    ship = row["object_id"].as_u64();
                                    complete = true;
                                }
                            }
                        } else {
                            if packet.metadata.packet_name.ends_with("/ SHIP_MOVE")
                                && ship.is_none()
                            {
                                let row: Value = serde_json::from_str(&packet.content.json)?;
                                ship = row["object_id"].as_u64();
                            }
                            if packet.metadata.packet_name == "RESPONSE_JOIN_CHANNEL" {
                                let row: Value = serde_json::from_str(&packet.content.json)?;
                                complete = row["channel_id"] == zone;
                            }
                        }
                    }
                }
                HandlerOutput::Messages(ms) => {
                    anyhow::ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                }
                HandlerOutput::Disconnected { .. } => {
                    anyhow::bail!("WWServer disconnected during join")
                }
                _ => {}
            }
        }
        live.receive(event, &mut target).await?;
        flush(&mut live).await;
        live.objects.tick();
        if complete {
            break;
        }
    }
    let source = Processors.object_source().unwrap();
    let rows = (source.list)(&*ctx.read().await);
    let id = ship.ok_or_else(|| anyhow::anyhow!("No matching Windward ship"))?;
    let card = (source.inspect)(&*ctx.read().await, id).unwrap();
    let name = card["name"].as_str().unwrap();
    let field = if mode == Mode::Player {
        assert_eq!(name, "Tentacli");
        assert_eq!(card["prefab"], "Ships/Sloop");
        "uid"
    } else {
        "x"
    };
    check_ship(&mut live, id, name, rows.len(), field).await?;
    cancel.cancel();
    timeout(Duration::from_secs(4), task).await???;
    recorder.finish(worker).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());

    let (mut replay, offline) = viewer().await?;
    let mut reader = session::ten::Reader::open(std::fs::File::open(path)?)?;
    let mut processors = Processors.get_processors();
    for index in 0..reader.index().len() {
        for record in reader.read_block(index)?.records() {
            if record.tag == session::BEGIN {
                let info = record.data.strip_prefix(b"windward\0").unwrap();
                (profile.restore)(info, &mut *offline.write().await)?;
            }
            if record.tag != session::INCOMING {
                continue;
            }
            let mut packet = session::decode_incoming(record.data)?;
            for processor in &mut processors {
                processor.process(&mut packet, offline.clone()).await?;
            }
            add_packet(&mut replay, PLUGIN_LABEL, packet).await;
            replay.objects.tick();
        }
    }
    assert_eq!(
        (source.inspect)(&*offline.read().await, id),
        Some(card.clone())
    );
    check_ship(&mut replay, id, name, rows.len(), field).await?;
    assert_eq!(
        live.log_viewer.history.count(1),
        replay.log_viewer.history.count(1)
    );
    Ok(())
}
