use super::*;
use crate::plugins::games::cs16::{
    Cs16Plugin,
    config::{Config, Connection},
};
use crate::plugins::utils::recording::{RecordTo, Recorder, Settings};
use crate::plugins::utils::replay::{Input, Replay};
use tokio::sync::mpsc;
use tokio::time::{Duration, timeout};
use tokio_util::sync::CancellationToken;

async fn inspect_team(app: &mut App, ctx: &SharedContext, id: u64, rows: usize) {
    // Team keys follow edicts and precede the C4 or hostage markers.
    input(app, KeyCode::End).await;
    for _ in 0..rows {
        if app.objects.selected().is_some_and(|(_, key, _)| key == id) {
            break;
        }
        input(app, KeyCode::Up).await;
    }
    let (_, selected, source) = app.objects.selected().unwrap();
    assert_eq!(selected, id);
    input(app, KeyCode::Enter).await;
    let card = (source.inspect)(&*ctx.read().await, id).unwrap();
    let screen = draw(app, 120, 22);
    let count = card["player_count"].as_u64().unwrap();
    assert_eq!(card["members"].as_array().unwrap().len(), count as usize);
    assert!(
        field_visible(&screen, "player_count", &count.to_string()),
        "{screen}"
    );
    if let Some(score) = card["score"].as_i64() {
        assert!(
            field_visible(&screen, "score", &score.to_string()),
            "{screen}"
        );
    }
    eprintln!(
        "Team {} score {}, players {}, alive {}, frags {}, deaths {}",
        card["name"], card["score"], count, card["alive_count"], card["frags"], card["deaths"]
    );
    input(app, KeyCode::Tab).await;
    input(app, KeyCode::Home).await;
}

async fn inspect_player(app: &mut App, id: u64, name: &str) {
    let card = draw(app, 220, 35);
    assert!(card.contains(name) && card.contains("Player"), "{card}");
    input(app, KeyCode::Char('h')).await;
    input(app, KeyCode::Char('f')).await;
    finish_search(app).await;
    assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, id)));
    assert!(app.log_viewer.history.count(0) > 0);
    input(app, KeyCode::Char('a')).await;
    input(app, KeyCode::End).await;
    assert!(app.log_viewer.history.count(1) > 0);
    let path = app.json_navigator.activity_path().unwrap().to_owned();
    assert!(path.starts_with("commands/"), "{path}");
    assert!(
        highlighted(app, MATCH_BG)
            .chars()
            .any(|c| c.is_ascii_digit())
    );
    input(app, KeyCode::Right).await;
    input(app, KeyCode::Esc).await;
    input(app, KeyCode::Esc).await;
    finish_search(app).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    for key in ['x', 'X'] {
        input(app, KeyCode::Char('o')).await;
        if key == 'x' {
            input(app, KeyCode::Tab).await;
        }
        input(app, KeyCode::Char(key)).await;
        assert_eq!(app.objects.exclusions().len(), 1);
        input(app, KeyCode::Char('o')).await;
        finish_search(app).await;
        for key in ['o', 'e', 'c', 'o'] {
            input(app, KeyCode::Char(key)).await;
        }
        finish_search(app).await;
        assert!(app.objects.exclusions().is_empty());
    }
}

#[tokio::test]
#[ignore = "requires a local HLDS or ReHLDS match with active players and a free HLTV slot"]
async fn cs16_live_and_recorded_tui() -> anyhow::Result<()> {
    let port = std::env::var("CS16_TEST_PORT")
        .unwrap_or("27015".into())
        .parse::<u16>()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("view.ten");
    let mut capture = Some(Recorder::start(
        Settings::default(),
        Some(RecordTo(Some(path.clone()))),
    )?);
    let source = Processors.object_source().unwrap();
    let mut originals = vec![];
    let mut player = None;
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
            ctx.write()
                .await
                .insert(capture.as_ref().unwrap().0.clone());
            let cfg = Config {
                connection: Connection {
                    host: format!("127.0.0.1:{port}"),
                    name: "Tentacli TUI".into(),
                    team: Default::default(),
                    password: String::new(),
                },
            };
            let (tx, rx) = mpsc::channel(16);
            let (packets, queue) = mpsc::channel(16);
            vec![Arc::new(Cs16Plugin::new(cfg)?).connect(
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
        let mut snapshots = vec![];
        let result = timeout(Duration::from_secs(40), async {
            while let Ok(event) = events.recv().await {
                let before = snapshots.len();
                for out in event.outputs.iter() {
                    match out {
                        HandlerOutput::Packets(batch) => {
                            for packet in batch
                                .iter()
                                .filter(|p| p.metadata.packet_type == PacketType::Incoming)
                            {
                                // A datagram may also carry game messages that take priority in its header.
                                if packet.content.json.contains("\"SVC_DELTAPACKETENTITIES\":")
                                    || packet.content.json.contains("\"SVC_PACKETENTITIES\":")
                                {
                                    snapshots.push(packet.content.json.clone());
                                }
                            }
                        }
                        HandlerOutput::Messages(ms) => anyhow::ensure!(
                            !ms.iter().any(|m| m.msg_type == MsgType::Error),
                            "{ms:?}"
                        ),
                        _ => {}
                    }
                }
                app.receive(event, &mut target).await?;
                flush(&mut app).await;
                app.objects.tick();
                if before == snapshots.len() {
                    continue;
                }
                if snapshots.len() == 3 {
                    let objects = (source.list)(&*ctx.read().await);
                    let selected = objects
                        .iter()
                        .find(|row| {
                            row.kind == "Player"
                                && row.position.is_some()
                                && !row.name.starts_with("Player slot")
                        })
                        .ok_or_else(|| anyhow::anyhow!("No named players on the map"))?;
                    let team = objects
                        .iter()
                        .find(|o| o.kind == "Team" && o.name != "SPECTATOR")
                        .ok_or_else(|| anyhow::anyhow!("No playing team on the map"))?;
                    assert!(
                        objects
                            .iter()
                            .all(|o| !o.name.is_empty() && o.name != "Unknown")
                    );
                    eprintln!(
                        "Replay={offline}, {} objects, {} events",
                        objects.len(),
                        app.log_viewer.history.count(1)
                    );
                    if offline {
                        assert_eq!(player, Some((selected.id, selected.name.clone())));
                    } else {
                        player = Some((selected.id, selected.name.clone()));
                    }
                    input(&mut app, KeyCode::Char('o')).await;
                    inspect_team(&mut app, &ctx, team.id, objects.len()).await;
                    // Visit a real map object in both sessions. With a matching
                    // local BSP on de_survivor this is the moving train.
                    if let Some(world) = ["Vehicle", "Animal", "Hostage", "Item", "Structure"]
                        .iter()
                        .find_map(|&kind| objects.iter().find(|o| o.kind == kind))
                    {
                        for _ in 0..objects.len() {
                            if app
                                .objects
                                .selected()
                                .is_some_and(|(_, id, _)| id == world.id)
                            {
                                break;
                            }
                            input(&mut app, KeyCode::Down).await;
                        }
                        assert_eq!(app.objects.selected().unwrap().1, world.id);
                        input(&mut app, KeyCode::Enter).await;
                        let screen = draw(&mut app, 180, 34);
                        let card = (source.inspect)(&*ctx.read().await, world.id).unwrap();
                        assert!(
                            screen.contains(&world.name)
                                && screen.contains(card["model"].as_str().unwrap()),
                            "{screen}"
                        );
                        assert!(
                            field_visible(&screen, "object_type", world.kind),
                            "{screen}"
                        );
                        if let Some(class) = card["map_class"].as_str() {
                            assert!(screen.contains(class), "{screen}");
                        }
                        eprintln!("World {} {}", world.kind, world.name);
                        input(&mut app, KeyCode::Tab).await;
                        input(&mut app, KeyCode::Home).await;
                    }
                    for _ in 0..objects.len() {
                        if app
                            .objects
                            .selected()
                            .is_some_and(|(_, id, _)| id == selected.id)
                        {
                            break;
                        }
                        input(&mut app, KeyCode::Down).await;
                    }
                    assert_eq!(app.objects.selected().unwrap().1, selected.id);
                    input(&mut app, KeyCode::Enter).await;
                }
                if snapshots.len() == 15 {
                    let (id, name) = player.as_ref().unwrap();
                    inspect_player(&mut app, *id, name).await;
                }
                if snapshots.len() >= 32 {
                    break;
                }
            }
            anyhow::ensure!(snapshots.len() >= 32, "Incomplete match");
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
        result??;
        if offline {
            anyhow::ensure!(snapshots == originals, "Replay diverged from live entities");
        } else {
            originals = snapshots;
            assert!((source.list)(&*ctx.read().await).is_empty());
        }
    }
    Ok(())
}
