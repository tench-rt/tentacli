use super::*;
use crate::plugins::games::mindustry::{
    MindustryPlugin, PLUGIN_LABEL, Processors, fixtures::*, opcodes::Opcode,
};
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
    let mut packet = MindustryPlugin::default()
        .get_reader()
        .read(&mut wire, &*ctx.read().await)?;
    if replay {
        let (bytes, _) = session::incoming(&packet)?;
        packet = session::decode_incoming(&bytes)?;
    }
    for mut processor in Processors.get_processors() {
        for out in processor
            .process(&mut packet, ctx.clone())
            .await?
            .unwrap_or_default()
        {
            if let HandlerOutput::Requests(requests) = out {
                for request in requests {
                    if let Request::SetContext(Some(update)) = request {
                        let mut guard = ctx.write().await;
                        update(&mut guard);
                        crate::client::plugin::notify_observer(PLUGIN_LABEL, &guard);
                    }
                }
            }
        }
    }
    add_packet(app, PLUGIN_LABEL, packet).await;
    app.objects.tick();
    Ok(())
}

#[tokio::test]
async fn mindustry_pin_learns_name_and_preserves_history_filter_and_hex() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, entities(&[player(42, None, 8.)]), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("Player at (8") && !list.contains("Unknown"),
            "{list}"
        );
        input(&mut app, KeyCode::Enter).await;
        feed(
            &mut app,
            &ctx,
            entities(&[player(42, Some("Nova"), 12.)]),
            replay,
        )
        .await?;
        let card = draw(&mut app, 200, 34);
        assert!(card.contains("Nova"), "{card}");
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 200, 34);
        assert!(
            changes.contains("Nova") && changes.contains("name"),
            "{changes}"
        );
        input(&mut app, KeyCode::F(3)).await;
        let narrow = draw(&mut app, 32, 18);
        assert!(
            narrow.contains("Nova") && narrow.contains("Object Observer"),
            "{narrow}"
        );
        input(&mut app, KeyCode::Tab).await;
        let viewer = draw(&mut app, 32, 18);
        assert!(
            viewer.contains("Object Viewer") && viewer.contains("Nova"),
            "{viewer}"
        );
        keys(&mut app, &[KeyCode::Tab, KeyCode::F(3)]).await;
        assert_eq!(draw(&mut app, 200, 34), changes);
        input(&mut app, KeyCode::Char('f')).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 42)));
        feed(&mut app, &ctx, building(42, 10), replay).await?;
        feed(
            &mut app,
            &ctx,
            entities(&[player(42, Some("Nova"), 16.)]),
            replay,
        )
        .await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(app.json_navigator.activity_path(), Some("entities/0/x"));
        // 16.0f is 41 80 00 00 in the expanded, big-endian body.
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("41800000")
        );
        input(&mut app, KeyCode::Right).await;
        let event = draw(&mut app, 180, 34);
        let selected = app.log_viewer.selected();
        for (width, height) in [(48, 12), (80, 16), (160, 28)] {
            input(&mut app, KeyCode::F(3)).await;
            assert!(draw(&mut app, width, height).contains("entities/0/x"));
            for _ in 0..3 {
                input(&mut app, KeyCode::Tab).await;
                draw(&mut app, width, height);
            }
            input(&mut app, KeyCode::F(3)).await;
            assert_eq!(app.log_viewer.selected(), selected);
            assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 42)));
            assert_eq!(draw(&mut app, 180, 34), event);
        }
        input(&mut app, KeyCode::Esc).await;
        input(&mut app, KeyCode::Esc).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        feed(
            &mut app,
            &ctx,
            frame(Opcode::PLAYER_DISCONNECT, &42i32.to_be_bytes()),
            replay,
        )
        .await?;
        input(&mut app, KeyCode::Char('o')).await;
        let history = draw(&mut app, 200, 34);
        assert!(history.contains("Left view"), "{history}");
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("Block 10") && !list.contains("Nova"),
            "{list}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_exclude_object_or_type_and_restore() -> anyhow::Result<()> {
    for (key, visible) in [('x', 2), ('X', 1)] {
        let (mut app, ctx) = viewer().await?;
        // The list sorts by ID. Exclude one player or all players. The
        // building at packed tile 7 must survive both filters.
        feed(
            &mut app,
            &ctx,
            entities(&[player(7, Some("Nova"), 8.)]),
            true,
        )
        .await?;
        feed(
            &mut app,
            &ctx,
            entities(&[player(8, Some("Zeta"), 8.)]),
            true,
        )
        .await?;
        feed(&mut app, &ctx, building(7, 10), true).await?;
        for ch in ['a', 'o', key, 'o'] {
            input(&mut app, KeyCode::Char(ch)).await;
        }
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(1), visible);
        let screen = draw(&mut app, 210, 30);
        assert!(screen.contains("Block 10"), "{screen}");
        for ch in ['o', 'e', 'c', 'o'] {
            input(&mut app, KeyCode::Char(ch)).await;
        }
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_mining_pin_follows_host_and_focuses_the_packed_target() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, mining_world(), replay).await?;
        feed(&mut app, &ctx, miner(1 << 16, 0, 0), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 210, 36);
        assert!(list.contains("mining copper"), "{list}");
        input(&mut app, KeyCode::Enter).await; // Host player 0
        feed(&mut app, &ctx, miner(1, 0, 0), replay).await?;
        let card = draw(&mut app, 210, 36);
        assert!(card.contains("lead"), "{card}");
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 210, 36);
        assert!(
            changes.contains("copper") && changes.contains("lead"),
            "{changes}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 0)));
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("entities/0/mine_tile")
        );
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("00000001")
        );
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_liquid_stack_pin_tracks_one_pipe_and_navigates_to_the_volume()
-> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, mining_world(), replay).await?;
        for wire in transport_tiles() {
            feed(&mut app, &ctx, wire, replay).await?;
        }
        feed(&mut app, &ctx, logistics(&[0, 1], Some((0, 8.5))), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        input(&mut app, KeyCode::End).await; // Liquid stack IDs sort after item stacks
        let list = draw(&mut app, 230, 40);
        assert!(
            list.contains("water 8.50") && list.contains("conveyor"),
            "{list}"
        );
        let (_, stack, _) = app.objects.selected().unwrap();
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, logistics(&[0, 1], Some((0, 2.5))), replay).await?;
        let card = draw(&mut app, 230, 40);
        assert!(
            card.contains("water") && card.contains("2.5") && card.contains("conduit"),
            "{card}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        feed(&mut app, &ctx, stockpile(&[(0, 200)]), replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, stack)));
        assert_eq!(app.log_viewer.history.count(0), 2);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("buildings/1/liquids/0/amount")
        );
        // The fluid module stores 2.5 as a big-endian float.
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("40200000")
        );
        feed(&mut app, &ctx, logistics(&[], None), replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        assert!((Processors.object_source().unwrap().inspect)(&*ctx.read().await, stack).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_sync_group_expands_to_individual_positions() -> anyhow::Result<()> {
    let (mut app, ctx) = viewer().await?;
    for x in [8., 12., 16.] {
        feed(
            &mut app,
            &ctx,
            entities(&[player(42, Some("Nova"), x)]),
            false,
        )
        .await?;
    }
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::End).await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("MOVEMENT ×2"), "{screen}");
    input(&mut app, KeyCode::Enter).await;
    let expanded = draw(&mut app, 200, 30);
    assert!(
        expanded.contains("(12.00, 24.00)") && expanded.contains("(16.00, 24.00)"),
        "{expanded}"
    );
    Ok(())
}

#[cfg(feature = "replay")]
#[tokio::test]
#[ignore = "requires a hosted Mindustry 160.9 map on loopback"]
async fn mindustry_host_and_replay_tui() -> anyhow::Result<()> {
    use crate::plugins::games::mindustry::config::Config;
    use crate::plugins::utils::recording::{RecordTo, Recorder, Settings};
    use crate::plugins::utils::replay::{Input, Replay};
    use tokio::sync::mpsc;
    use tokio::time::{Duration, timeout};
    use tokio_util::sync::CancellationToken;

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("view.ten");
    let (writer, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let mut capture = Some((writer, worker));
    let mut live_snapshots = vec![];
    for offline in [false, true] {
        let ctx = SharedContext::default();
        let cancel = CancellationToken::new();
        let (output, mut events) = async_broadcast::broadcast(256);
        let mut app = app_with_context(ctx.clone()).await;
        let tasks = if offline {
            ctx.write().await.insert(Input {
                path: Some(path.clone()),
                realtime: Some(true),
            });
            let tasks =
                Replay.get_tasks(events.clone(), Arc::default(), cancel.clone(), ctx.clone())?;
            drop(output);
            tasks
        } else {
            let config: Config = ConfigParser::parse_from_file("mindustry/connection.toml")?;
            anyhow::ensure!(
                config.connection.host.starts_with("127.0.0.1:"),
                "Requires loopback"
            );
            ctx.write()
                .await
                .insert(capture.as_ref().unwrap().0.clone());
            let (tx, rx) = mpsc::channel(16);
            let (packets, queue) = mpsc::channel(16);
            vec![Arc::new(MindustryPlugin::new(config)?).connect(
                rx,
                tx,
                packets,
                queue,
                output,
                cancel.clone(),
                ctx.clone(),
            )]
        };
        let mut target = PLUGIN_LABEL;
        let mut snapshots = 0;
        let mut snapshot_data = vec![];
        let mut pinned = None;
        let check = timeout(Duration::from_secs(30), async {
            while let Ok(event) = events.recv().await {
                let mut snapshot = false;
                for out in event.outputs.iter() {
                    match out {
                        HandlerOutput::Packets(batch) => {
                            for packet in batch
                                .iter()
                                .filter(|p| p.metadata.packet_name == "ENTITY_SNAPSHOT")
                            {
                                snapshot = true;
                                snapshot_data.push(packet.content.json.clone());
                            }
                        }
                        HandlerOutput::Messages(ms) => anyhow::ensure!(
                            !ms.iter().any(|m| matches!(m.msg_type, MsgType::Error)),
                            "{ms:?}"
                        ),
                        _ => {}
                    }
                }
                app.receive(event, &mut target).await?;
                flush(&mut app).await;
                app.objects.tick();
                if !snapshot {
                    continue;
                }
                snapshots += 1;
                if snapshots == 3 {
                    let source = Processors.object_source().unwrap();
                    let objects = (source.list)(&*ctx.read().await);
                    anyhow::ensure!(
                        objects.iter().any(|obj| obj.kind == "Player"),
                        "Missing player"
                    );
                    anyhow::ensure!(
                        objects
                            .iter()
                            .all(|obj| !obj.name.is_empty() && obj.name != "Unknown"),
                        "Missing object name"
                    );
                    eprintln!(
                        "Replay={offline}: {} objects, {} events",
                        objects.len(),
                        app.log_viewer.history.count(1)
                    );
                    input(&mut app, KeyCode::Char('o')).await;
                    let (_, id, _) = app.objects.selected().unwrap();
                    pinned = Some(id);
                    input(&mut app, KeyCode::Enter).await;
                }
                if snapshots == 7 {
                    input(&mut app, KeyCode::Char('h')).await;
                    input(&mut app, KeyCode::Char('f')).await;
                    finish_search(&mut app).await;
                    assert_eq!(
                        app.log_viewer.filter_target(),
                        Some((PLUGIN_LABEL, pinned.unwrap()))
                    );
                    input(&mut app, KeyCode::Char('a')).await;
                    input(&mut app, KeyCode::End).await;
                    anyhow::ensure!(
                        app.log_viewer.history.count(1) > 0,
                        "Missing filtered events"
                    );
                    anyhow::ensure!(
                        app.json_navigator.activity_path().is_some(),
                        "Missing event path"
                    );
                    anyhow::ensure!(
                        !highlighted(&mut app, MATCH_BG).trim().is_empty(),
                        "No event hex"
                    );
                    input(&mut app, KeyCode::Right).await;
                    input(&mut app, KeyCode::Esc).await;
                    input(&mut app, KeyCode::Esc).await;
                    finish_search(&mut app).await;
                    assert_eq!(app.log_viewer.filter_target(), None);
                    for key in ['x', 'X'] {
                        input(&mut app, KeyCode::Char('o')).await;
                        if key == 'x' {
                            input(&mut app, KeyCode::Tab).await;
                        }
                        input(&mut app, KeyCode::Char(key)).await;
                        assert_eq!(app.objects.exclusions().len(), 1);
                        input(&mut app, KeyCode::Char('o')).await;
                        finish_search(&mut app).await;
                        for ch in ['o', 'e', 'c', 'o'] {
                            input(&mut app, KeyCode::Char(ch)).await;
                        }
                        finish_search(&mut app).await;
                        assert!(app.objects.exclusions().is_empty());
                    }
                }
                if !offline && snapshots >= 20 {
                    break;
                }
            }
            anyhow::ensure!(snapshots >= 10, "Incomplete session: {snapshots} snapshots");
            Ok::<_, anyhow::Error>(())
        })
        .await;
        cancel.cancel();
        for task in tasks {
            task.await??;
        }
        if let Some((writer, worker)) = capture.take() {
            writer.finish(worker).await?;
        }
        check??;
        if offline {
            anyhow::ensure!(
                snapshot_data.starts_with(&live_snapshots),
                "Replay diverged from live entities"
            );
            eprintln!(
                "Verified {} live snapshots against replay",
                live_snapshots.len()
            );
        } else {
            live_snapshots = snapshot_data;
        }
        assert!((Processors.object_source().unwrap().list)(&*ctx.read().await).is_empty());
    }
    Ok(())
}
