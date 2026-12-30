use super::*;
use crate::plugins::games::necesse::{NecessePlugin, PLUGIN_LABEL, Processors, fixtures::*};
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
    let mut packet = NecessePlugin::default()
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
async fn necesse_pin_history_and_filter_survive_late_player_name() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, movement(0, 8.0), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("Player in slot 0") && list.contains("8, 64, 0"),
            "{list}"
        );
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, appearance(0, "Visitor"), replay).await?;
        assert_eq!(app.objects.selected().unwrap().1, 1);
        let card = draw(&mut app, 200, 34);
        // The details and event log may show the name even if the pin is stale.
        let title = card.lines().find(|line| line.contains("1/1")).unwrap();
        assert!(
            title.contains("Visitor") && !title.contains("Player in slot"),
            "{title}"
        );
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 200, 34);
        assert!(
            changes.contains("Visitor") && changes.contains("name"),
            "{changes}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 1)));
        feed(&mut app, &ctx, mob(-17), replay).await?;
        let wire = movement(0, 12.25);
        // Position follows the level hash, slot, flags and teleport counter.
        // The two-byte opcode is outside the HEX panel.
        let expected = "41440000"; // 12.25 in network byte order
        feed(&mut app, &ctx, wire, replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(app.json_navigator.activity_path(), Some("position/x"));
        let hex = highlighted(&mut app, MATCH_BG).replace(' ', "");
        assert!(hex.contains(expected), "{expected} not in {hex}");
        input(&mut app, KeyCode::Right).await;
        input(&mut app, KeyCode::Esc).await;
        input(&mut app, KeyCode::Esc).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        feed(&mut app, &ctx, disconnect(0), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let card = draw(&mut app, 200, 34);
        assert!(card.contains("Left view"), "{card}");
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("cow") && !list.contains("0x00000001"),
            "{list}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn necesse_exclusions_follow_the_same_ids_and_types_as_packets() -> anyhow::Result<()> {
    for replay in [false, true] {
        for (key, visible) in [('x', 2), ('X', 1)] {
            let (mut app, ctx) = viewer().await?;
            for uid in [-1_234, 45_678] {
                feed(&mut app, &ctx, mob(uid), replay).await?;
            }
            feed(&mut app, &ctx, appearance(0, "Visitor"), replay).await?;
            for ch in ['a', 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            if app.objects.selected().unwrap().1 == 3 {
                input(&mut app, KeyCode::Down).await;
            }
            for ch in [key, 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), visible);
            // Exclusions hide matching events, leaving the packet log intact.
            assert_eq!(app.log_viewer.history.count(0), 3);
            assert!(draw(&mut app, 200, 34).contains("Visitor"));
            for ch in ['o', 'e', 'c', 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), 3);
            assert_eq!(app.log_viewer.history.count(0), 3);
        }
    }
    Ok(())
}

#[tokio::test]
async fn necesse_grouped_moves_keep_links_to_individual_updates() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, appearance(0, "Visitor"), replay).await?;
        for x in [9., 10., 11.] {
            feed(&mut app, &ctx, movement(0, x), replay).await?;
        }
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        let grouped = draw(&mut app, 200, 34);
        assert!(grouped.contains("Player movement ×3"), "{grouped}");
        input(&mut app, KeyCode::Enter).await;
        input(&mut app, KeyCode::Down).await;
        input(&mut app, KeyCode::Enter).await;
        let screen = draw(&mut app, 200, 34);
        assert!(
            screen.contains("9, 64") && screen.contains("11, 64"),
            "{screen}"
        );
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.json_navigator.activity_path(), Some("position/x"));
    }
    Ok(())
}
