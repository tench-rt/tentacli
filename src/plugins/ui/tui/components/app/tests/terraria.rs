use super::*;
use crate::plugins::games::terraria::{
    PLUGIN_LABEL, Processors, TerrariaPlugin, fixtures::*, opcodes::Opcode,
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
    let mut packet = TerrariaPlugin::default()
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
async fn terraria_pin_keeps_history_and_filter_when_name_arrives() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, movement(7, 8.), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("Player at (8") && list.contains("slot 7"),
            "{list}"
        );
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, player(7, "Nova"), replay).await?;
        let card = draw(&mut app, 200, 34);
        assert!(card.contains("Nova"), "{card}");
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 200, 34);
        assert!(
            changes.contains("Nova") && changes.contains("name"),
            "{changes}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        let (label, id) = app.log_viewer.filter_target().unwrap();
        assert_eq!(label, PLUGIN_LABEL);
        assert_eq!(id as u32, 7);
        // NPC slot 7 and player slot 7 belong to different tables.
        feed(&mut app, &ctx, guide(7, 1, 16.), replay).await?;
        feed(&mut app, &ctx, movement(7, 16.), replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(app.json_navigator.activity_path(), Some("x"));
        // The highlight must cover 16.0f in little endian, after six bytes of controls.
        assert!(
            highlighted(&mut app, MATCH_BG)
                .replace(' ', "")
                .contains("00008041")
        );
        input(&mut app, KeyCode::Right).await;
        input(&mut app, KeyCode::Esc).await;
        input(&mut app, KeyCode::Esc).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        feed(
            &mut app,
            &ctx,
            frame(Opcode::PLAYER_ACTIVE, &[7, 0]),
            replay,
        )
        .await?;
        input(&mut app, KeyCode::Char('o')).await;
        let history = draw(&mut app, 200, 34);
        assert!(history.contains("Left view"), "{history}");
        // Reassignment must neither revive the old pin nor rename it.
        feed(&mut app, &ctx, player(7, "Terra"), replay).await?;
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 200, 34);
        // The Activity pane retains Nova's past events alongside the list.
        let players: Vec<_> = list
            .lines()
            .filter(|line| line.contains("0x") && line.contains("Player"))
            .collect();
        assert!(
            list.contains("Guide") && players.len() == 1 && players[0].contains("Terra"),
            "{list}"
        );
        let source = Processors.object_source().unwrap();
        assert!((source.inspect)(&*ctx.read().await, id).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn terraria_exclusions_distinguish_object_and_type() -> anyhow::Result<()> {
    for replay in [false, true] {
        for (key, visible) in [('x', 2), ('X', 1)] {
            let (mut app, ctx) = viewer().await?;
            feed(&mut app, &ctx, player(7, "Nova"), replay).await?;
            feed(&mut app, &ctx, player(8, "Terra"), replay).await?;
            feed(&mut app, &ctx, guide(7, 1, 16.), replay).await?;
            for ch in ['a', 'o', key, 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), visible);
            let screen = draw(&mut app, 210, 30);
            assert!(
                screen.contains("Guide") && !screen.contains("Nova"),
                "{screen}"
            );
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
async fn terraria_group_opens_individual_movement_samples() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        for x in [8., 12., 16.] {
            feed(&mut app, &ctx, movement(7, x), replay).await?;
        }
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        let screen = draw(&mut app, 200, 30);
        assert!(screen.contains("MOVEMENT ×2"), "{screen}");
        input(&mut app, KeyCode::Enter).await;
        let expanded = draw(&mut app, 200, 30);
        assert!(
            expanded.contains("(12.0, 24.0)") && expanded.contains("(16.0, 24.0)"),
            "{expanded}"
        );
    }
    Ok(())
}

// Drive the live TCP client and the offline decoder with exactly the same
// incoming records. A capture from a fresh Classic world includes a Guide
// whose personal name arrives only after the town NPC query.
#[cfg(feature = "replay")]
#[tokio::test]
#[ignore = "set TERRARIA_TEST_RECORDING to a vanilla spawn session with a Guide"]
async fn terraria_captured_world_tui() -> anyhow::Result<()> {
    use crate::plugins::games::terraria::config::Config;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::time::{Duration, timeout};
    use tokio_util::sync::CancellationToken;

    let path = std::env::var("TERRARIA_TEST_RECORDING")?;
    let mut reader = session::ten::Reader::open(std::fs::File::open(path)?)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut config: Config = ConfigParser::parse_from_file("terraria/connection.toml")?;
    config.connection.host = listener.local_addr()?.to_string();
    config.connection.password.clear();
    let plugin = Arc::new(TerrariaPlugin::new(config)?);
    let cancel = CancellationToken::new();
    let (output, mut events) = async_broadcast::broadcast(256);
    let (tx, rx) = mpsc::channel(16);
    let (packets, queue) = mpsc::channel(16);
    let ctx = SharedContext::default();
    let mut live = app_with_context(ctx.clone()).await;
    let (mut replay, offline) = viewer().await?;
    let task = plugin
        .clone()
        .connect(rx, tx, packets, queue, output, cancel.clone(), ctx.clone());
    let (mut server, _) = timeout(Duration::from_secs(5), listener.accept()).await??;
    server.set_nodelay(true)?;
    let source = Processors.object_source().unwrap();
    let mut guide_id = None;
    let mut incoming = 0;
    let mut serializer = plugin.get_serializer();
    let mut target = PLUGIN_LABEL;
    for block in 0..reader.index().len() {
        for record in reader
            .read_block(block)?
            .records()
            .filter(|r| r.tag == session::INCOMING)
        {
            let mut packet = session::decode_incoming(record.data)?;
            let wire = serializer.serialize(&packet, &CtxMap::new())?;
            server.write_all(&wire).await?;
            // Wait for this single frame before advancing the server, so a
            // late name cannot race past the pin on a fast test machine.
            loop {
                let event = timeout(Duration::from_secs(5), events.recv()).await??;
                let mut received = false;
                for out in event.outputs.iter() {
                    match out {
                        HandlerOutput::Packets(batch) => {
                            for p in batch
                                .iter()
                                .filter(|p| p.metadata.packet_type == PacketType::Incoming)
                            {
                                assert_eq!(p.metadata.packet_name, packet.metadata.packet_name);
                                received = true;
                            }
                        }
                        HandlerOutput::Messages(ms) => anyhow::ensure!(
                            !ms.iter().any(|m| m.msg_type == MsgType::Error),
                            "{ms:?}"
                        ),
                        _ => {}
                    }
                }
                live.receive(event, &mut target).await?;
                flush(&mut live).await;
                if received {
                    break;
                }
            }
            live.objects.tick();
            for mut processor in Processors.get_processors() {
                processor.process(&mut packet, offline.clone()).await?;
            }
            add_packet(&mut replay, PLUGIN_LABEL, packet).await;
            replay.objects.tick();
            incoming += 1;
            if guide_id.is_none() {
                let objects = (source.list)(&*ctx.read().await);
                if let Some(guide) = objects
                    .iter()
                    .find(|r| r.kind == "NPC" && r.name == "Guide")
                {
                    guide_id = Some(guide.id);
                    for app in [&mut live, &mut replay] {
                        input(app, KeyCode::Char('o')).await;
                        for _ in 0..objects.len() {
                            if app
                                .objects
                                .selected()
                                .is_some_and(|(_, id, _)| id == guide.id)
                            {
                                break;
                            }
                            input(app, KeyCode::Down).await;
                        }
                        assert_eq!(app.objects.selected().unwrap().1, guide.id);
                        input(app, KeyCode::Enter).await;
                    }
                }
            }
        }
    }
    let id = guide_id.ok_or_else(|| anyhow::anyhow!("No initial Guide in recording"))?;
    let objects = (source.list)(&*ctx.read().await);
    let copy = (source.list)(&*offline.read().await);
    assert_eq!(objects.len(), copy.len());
    for (actual, restored) in objects.iter().zip(&copy) {
        assert_eq!(
            (actual.id, actual.kind, &actual.name),
            (restored.id, restored.kind, &restored.name)
        );
    }
    let card = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(
        (source.inspect)(&*offline.read().await, id).as_ref(),
        Some(&card)
    );
    let name = card["given_name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap();
    assert!(objects.iter().any(|row| row.kind == "Chest"));
    assert!(
        objects
            .iter()
            .all(|row| !row.name.is_empty() && row.name != "Unknown")
    );
    for app in [&mut live, &mut replay] {
        let view = draw(app, 200, 34);
        assert!(view.contains(name), "{view}");
        input(app, KeyCode::Char('h')).await;
        input(app, KeyCode::Char('f')).await;
        finish_search(app).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, id)));
        input(app, KeyCode::Char('a')).await;
        input(app, KeyCode::End).await;
        assert!(app.log_viewer.history.count(1) > 0);
        assert!(app.json_navigator.activity_path().is_some());
        assert!(!highlighted(app, MATCH_BG).trim().is_empty());
        input(app, KeyCode::Right).await;
        input(app, KeyCode::Esc).await;
        input(app, KeyCode::Esc).await;
        finish_search(app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
    }
    eprintln!(
        "{incoming} incoming frames, {} objects, {} events",
        objects.len(),
        live.log_viewer.history.count(1)
    );
    assert_eq!(
        live.log_viewer.history.count(1),
        replay.log_viewer.history.count(1)
    );
    cancel.cancel();
    timeout(Duration::from_secs(3), task).await???;
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}
