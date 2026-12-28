use super::*;
use crate::plugins::games::barony::{
    BaronyPlugin, PLUGIN_LABEL, Processors,
    fixtures::{entity, skill},
};
use crate::plugins::ui::tui::theme::MATCH_BG;

async fn feed(app: &mut App, ctx: &SharedContext, mut wire: Vec<u8>) -> anyhow::Result<()> {
    let mut packet = BaronyPlugin::default()
        .get_reader()
        .read(&mut wire, &*ctx.read().await)?;
    for mut processor in Processors.get_processors() {
        processor.process(&mut packet, ctx.clone()).await?;
    }
    add_packet(app, PLUGIN_LABEL, packet).await;
    // The real event loop drains pending pin snapshots on the next TUI tick.
    app.objects.tick();
    Ok(())
}

async fn viewer() -> anyhow::Result<(App, SharedContext)> {
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    Ok((app_with_context(ctx.clone()).await, ctx))
}

#[tokio::test]
async fn barony_object_pin_activity_and_packet_filter_share_the_entity_uid() -> anyhow::Result<()> {
    let (mut app, ctx) = viewer().await?;
    let uid = 42;
    feed(&mut app, &ctx, entity(uid, 2, 8, 0, 1)).await?; // Door sprite.
    input(&mut app, KeyCode::Char('o')).await;
    let screen = draw(&mut app, 180, 34);
    assert!(
        screen.contains("Door") && screen.contains("0x0000002A"),
        "{screen}"
    );
    input(&mut app, KeyCode::Enter).await;
    feed(&mut app, &ctx, skill(uid, 3, 1)).await?; // Door opens.
    let screen = draw(&mut app, 180, 34);
    assert!(screen.contains("Door opened"), "{screen}");
    input(&mut app, KeyCode::Char('h')).await;
    input(&mut app, KeyCode::Char('g')).await; // Expand both changes from ENTS.
    let changes = draw(&mut app, 180, 34);
    assert!(
        changes.contains("state") && changes.contains("open") && !changes.contains("Door opened"),
        "{changes}"
    );
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(
        app.log_viewer.filter_target(),
        Some((PLUGIN_LABEL, uid.into()))
    );
    feed(&mut app, &ctx, entity(51, 185, 7, 0, 1)).await?; // Unrelated lever.
    feed(&mut app, &ctx, skill(uid, 3, 0)).await?;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 3);
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.history.count(1), 3);
    let screen = draw(&mut app, 180, 34);
    assert!(
        screen.contains("Door closed") && !screen.contains("Lever #51"),
        "{screen}"
    );
    assert_eq!(app.json_navigator.activity_path(), Some("value"));
    assert!(
        highlighted(&mut app, MATCH_BG)
            .replace(' ', "")
            .contains("00000000")
    );
    input(&mut app, KeyCode::Esc).await;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    assert_eq!(app.log_viewer.history.count(0), 4);
    let mut remove = b"ENTD".to_vec();
    remove.extend(uid.to_be_bytes());
    feed(&mut app, &ctx, remove).await?;
    input(&mut app, KeyCode::Char('o')).await;
    let history = draw(&mut app, 180, 34);
    assert!(history.contains("Left view"), "{history}");
    input(&mut app, KeyCode::Tab).await;
    let screen = draw(&mut app, 180, 34);
    assert!(
        screen.contains("Lever") && !screen.contains("0x0000002A"),
        "{screen}"
    );
    Ok(())
}

#[tokio::test]
async fn barony_exclude_object_or_type_retains_other_activity_and_restores_history()
-> anyhow::Result<()> {
    for (key, visible) in [('x', 2), ('X', 1)] {
        let (mut app, ctx) = viewer().await?;
        // Doors share GameObject with levers. Gold remains in Item.
        for (uid, sprite) in [(11, 2), (12, 2), (13, 130)] {
            feed(&mut app, &ctx, entity(uid, sprite, 9, 0, 1)).await?;
        }
        for ch in ['a', 'o', key, 'o'] {
            input(&mut app, KeyCode::Char(ch)).await;
        }
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(1), visible);
        assert!(draw(&mut app, 210, 30).contains("Gold #13"));
        for ch in ['o', 'e', 'c', 'o'] {
            input(&mut app, KeyCode::Char(ch)).await;
        }
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
    }
    Ok(())
}

#[tokio::test]
async fn barony_movement_group_expands_to_individual_updates() -> anyhow::Result<()> {
    let (mut app, ctx) = viewer().await?;
    for (tick, x) in [(1, 8), (2, 9), (3, 10)] {
        feed(&mut app, &ctx, entity(42, 113, x, 1, tick)).await?;
    }
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::End).await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("MOVEMENT ×2"), "{screen}");
    input(&mut app, KeyCode::Enter).await;
    let expanded = draw(&mut app, 200, 30);
    assert!(
        expanded.contains("(9.00, 12.00, -1.00)") && expanded.contains("(10.00, 12.00, -1.00)"),
        "{expanded}"
    );
    Ok(())
}
