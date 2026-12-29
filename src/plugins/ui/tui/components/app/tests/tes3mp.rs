use super::*;
use crate::plugins::games::tes3mp::{
    PLUGIN_LABEL, Processors, Tes3mpPlugin, fixtures::*, opcodes::Opcode as Op,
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
    let mut packet = Tes3mpPlugin::default()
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
async fn tes3mp_pin_history_and_filter_survive_late_player_name() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, movement(42, 8.0), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("GUID 42") && list.contains("8, 0, 0"),
            "{list}"
        );
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, player(42, "Visitor"), replay).await?;
        assert_eq!(app.objects.selected().unwrap().1, 42);
        let card = draw(&mut app, 200, 34);
        assert!(
            card.contains("Visitor") && card.contains("Dark Elf"),
            "{card}"
        );
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 200, 34);
        assert!(
            changes.contains("Visitor") && changes.contains("name"),
            "{changes}"
        );
        input(&mut app, KeyCode::Char('f')).await;
        assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 42)));
        // A cell reference numbered 42 is unrelated to player GUID 42.
        feed(
            &mut app,
            &ctx,
            actor_list("Inn", 1, &[(42, "mudcrab")]),
            replay,
        )
        .await?;
        let wire = movement(42, 12.25);
        // Bits 227..243 intersect five nibbles, ending before the low
        // nibble of byte 30. The opcode isn't part of the HEX panel.
        let expected = format!(
            "{:02X}{:02X}{:X}",
            wire[1 + 28],
            wire[1 + 29],
            wire[1 + 30] >> 4
        );
        feed(&mut app, &ctx, wire, replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(app.json_navigator.activity_path(), Some("position/x"));
        let hex = highlighted(&mut app, MATCH_BG).replace(' ', "");
        assert!(hex.contains(&expected), "{expected} not in {hex}");
        input(&mut app, KeyCode::Right).await;
        input(&mut app, KeyCode::Esc).await;
        input(&mut app, KeyCode::Esc).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        let mut leave = vec![Op::ID_USER_DISCONNECTED];
        leave.extend(42u64.to_be_bytes());
        feed(&mut app, &ctx, leave, replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let card = draw(&mut app, 200, 34);
        assert!(card.contains("Left view"), "{card}");
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("mudcrab") && !list.contains("0x0000002A"),
            "{list}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn tes3mp_exclusions_follow_the_same_ids_and_types_as_packets() -> anyhow::Result<()> {
    for replay in [false, true] {
        for (key, visible) in [('x', 2), ('X', 1)] {
            let (mut app, ctx) = viewer().await?;
            for name in ["Inn", "Market"] {
                feed(
                    &mut app,
                    &ctx,
                    actor_list(name, 1, &[(10, "mudcrab")]),
                    replay,
                )
                .await?;
            }
            feed(&mut app, &ctx, player(42, "Visitor"), replay).await?;
            for ch in ['a', 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            if app.objects.selected().unwrap().1 == 42 {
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
async fn tes3mp_actor_pin_header_tracks_late_name_and_cell_change() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, actors("Inn", &[(101, 80.)], None), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        input(&mut app, KeyCode::Enter).await;
        let pinned = app.objects.selected().unwrap().1;
        for (wire, label) in [
            (actor_list("Inn", 1, &[(101, "mudcrab")]), "mudcrab · Inn"),
            (
                actors("Inn", &[(101, 96.)], Some("Market")),
                "mudcrab · Market",
            ),
        ] {
            feed(&mut app, &ctx, wire, replay).await?;
            let card = draw(&mut app, 200, 34);
            // Look at the title itself, not just the ref_id in Current state.
            let title = card.lines().find(|line| line.contains("1/1")).unwrap();
            assert!(title.contains(label), "{title}");
            assert_eq!(app.objects.selected().unwrap().1, pinned);
        }
    }
    Ok(())
}

#[tokio::test]
async fn tes3mp_grouped_actor_moves_open_individual_packet_fields() -> anyhow::Result<()> {
    for replay in [false, true] {
        let (mut app, ctx) = viewer().await?;
        feed(&mut app, &ctx, actor_list("Inn", 0, &[(7, "rat")]), replay).await?;
        for x in [9., 10., 11.] {
            feed(&mut app, &ctx, actors("Inn", &[(7, x)], None), replay).await?;
        }
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        let grouped = draw(&mut app, 200, 34);
        assert!(grouped.contains("Actor moved ×3"), "{grouped}");
        input(&mut app, KeyCode::Enter).await;
        input(&mut app, KeyCode::Down).await;
        input(&mut app, KeyCode::Enter).await;
        let screen = draw(&mut app, 200, 34);
        assert!(
            screen.contains("(9.0, 0.0, 0.0)") && screen.contains("(11.0, 0.0, 0.0)"),
            "{screen}"
        );
        input(&mut app, KeyCode::End).await;
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("actors/0/position/x")
        );
    }
    Ok(())
}
