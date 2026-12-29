use super::*;
use crate::plugins::games::cs16::{PLUGIN_LABEL, Processors, fixtures};
use crate::plugins::ui::tui::theme::MATCH_BG;

#[cfg(feature = "replay")]
#[path = "cs16/live.rs"]
mod live;

fn modes() -> impl Iterator<Item = bool> {
    [false, true]
        .into_iter()
        .filter(|replay| !*replay || cfg!(any(feature = "recording", feature = "replay")))
}

async fn viewer(replay: bool) -> anyhow::Result<(App, SharedContext)> {
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    fixtures::feed(&ctx, 1, fixtures::signon(), replay).await?;
    Ok((app_with_context(ctx.clone()).await, ctx))
}

async fn feed(
    app: &mut App,
    ctx: &SharedContext,
    sequence: u32,
    commands: Vec<u8>,
    replay: bool,
) -> anyhow::Result<()> {
    let packet = fixtures::feed(ctx, sequence, commands, replay).await?;
    add_packet(app, PLUGIN_LABEL, packet).await;
    app.objects.tick();
    Ok(())
}

fn field_visible(screen: &str, field: &str, value: &str) -> bool {
    screen.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.any(|word| word == field) && words.next() == Some(value)
    })
}

#[tokio::test]
async fn cs16_team_properties_update_above_a_long_roster() -> anyhow::Result<()> {
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        let mut setup = fixtures::register(97, "ScoreInfo", 9);
        setup.extend(fixtures::team_score("CT", 2));
        // Eight names alone would put the score below the visible area.
        for slot in 1..=8 {
            setup.extend(fixtures::player(slot, &format!("Defender {slot}")));
            setup.extend(fixtures::score_info(slot, 2, 1, 0));
            setup.extend([93, slot, 228]); // Individual HLTV health, 100 HP
        }
        feed(&mut app, &ctx, 2, setup, replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        input(&mut app, KeyCode::End).await;
        input(&mut app, KeyCode::Enter).await;
        let before = draw(&mut app, 120, 22);
        assert!(field_visible(&before, "score", "2"), "{before}");
        assert!(field_visible(&before, "player_count", "8"), "{before}");
        assert!(field_visible(&before, "alive_count", "8"), "{before}");
        assert!(field_visible(&before, "frags", "8"), "{before}");

        let mut kill = vec![92, 7, 9, 3, 0];
        kill.extend(b"usp\0");
        feed(&mut app, &ctx, 3, kill, replay).await?;
        let after = draw(&mut app, 120, 22);
        assert!(field_visible(&after, "alive_count", "7"), "{after}");
        assert!(field_visible(&after, "player_count", "8"), "{after}");

        // The dead player switches to the other side. TeamScore is a
        // separate command and must not require reopening the pinned CT.
        let mut update = fixtures::score_info(3, 1, 1, 1);
        update.extend(fixtures::team_score("CT", 3));
        feed(&mut app, &ctx, 4, update, replay).await?;
        let after = draw(&mut app, 120, 22);
        assert!(field_visible(&after, "score", "3"), "{after}");
        assert!(field_visible(&after, "player_count", "7"), "{after}");
        assert!(field_visible(&after, "frags", "7"), "{after}");
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let history = draw(&mut app, 210, 42);
        for (field, change) in [("score", "2 → 3"), ("player_count", "8 → 7")] {
            assert!(
                history
                    .lines()
                    .any(|line| line.contains(field) && line.contains(change)),
                "{history}"
            );
        }
        input(&mut app, KeyCode::Char('f')).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
    }
    Ok(())
}

#[tokio::test]
async fn cs16_pinned_slot_keeps_history_and_filters_until_disconnect() -> anyhow::Result<()> {
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        feed(&mut app, &ctx, 2, fixtures::full(7, 8), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let list = draw(&mut app, 200, 34);
        assert!(
            list.contains("slot 7") && list.contains("(8, 0, 0)"),
            "{list}"
        );
        input(&mut app, KeyCode::Enter).await;
        feed(&mut app, &ctx, 3, fixtures::player(7, "Nova"), replay).await?;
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
        assert_eq!(id as u16, 7);
        feed(&mut app, &ctx, 4, fixtures::player(8, "Terra"), replay).await?;
        feed(&mut app, &ctx, 5, fixtures::update(2, 7, Some(12)), replay).await?;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.history.count(0), 3);
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 3);
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("commands/0/SVC_DELTAPACKETENTITIES/updates/0/fields/origin[0]")
        );
        // X starts at bit 113. Only the low nibble of the last byte
        // intersects this field, and the header shows the unpacked value.
        let hex = highlighted(&mut app, MATCH_BG).replace(' ', "");
        assert!(hex.ends_with("80010"), "{hex}");
        assert!(draw(&mut app, 200, 25).contains("000e–0010 → C0 00"));
        input(&mut app, KeyCode::Right).await;
        input(&mut app, KeyCode::Esc).await;
        input(&mut app, KeyCode::Esc).await;
        finish_search(&mut app).await;
        assert_eq!(app.log_viewer.filter_target(), None);
        assert_eq!(app.log_viewer.history.count(0), 4);
        feed(&mut app, &ctx, 6, fixtures::player(7, ""), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        let history = draw(&mut app, 200, 34);
        assert!(history.contains("Left view"), "{history}");
        feed(&mut app, &ctx, 7, fixtures::player(7, "Erik"), replay).await?;
        input(&mut app, KeyCode::Tab).await;
        let list = draw(&mut app, 200, 34);
        assert!(list.contains("Erik") && list.contains("Terra"), "{list}");
        assert!((Processors.object_source().unwrap().inspect)(&*ctx.read().await, id).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn cs16_left_activity_column_displays_radio_call_and_opens_the_caption() -> anyhow::Result<()>
{
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        feed(&mut app, &ctx, 2, fixtures::radio_setup(), replay).await?;
        let radio = [fixtures::enemy_spotted(7), fixtures::radio_caption(true)].concat();
        feed(&mut app, &ctx, 3, radio, replay).await?;
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        assert_eq!(app.log_viewer.history.count(1), 2); // JOINED then one RADIO
        for width in [160, 120, 80, 160] {
            let screen = draw(&mut app, width, 30);
            assert!(
                screen.lines().any(|line| {
                    let column = line
                        .chars()
                        .take(usize::from(width) * 2 / 5)
                        .collect::<String>();
                    column.contains("RADIO") && column.contains("Enemy spotted")
                }),
                "{screen}"
            );
        }
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("commands/1/TextMsg/arguments/3")
        );
        let hex = highlighted(&mut app, MATCH_BG).replace(' ', "");
        assert!(hex.contains("23456e656d79"), "{hex}"); // #Enemy
    }
    Ok(())
}

#[tokio::test]
async fn cs16_distinguishes_a_held_weapon_from_dropped_and_map_items() -> anyhow::Result<()> {
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        feed(
            &mut app,
            &ctx,
            2,
            fixtures::held_and_dropped_weapons(),
            replay,
        )
        .await?;
        input(&mut app, KeyCode::Char('o')).await;
        // With several games enabled the Source column takes some of
        // the name's width. The status should still be readable before
        // expanding the terminal to check the full entity numbers.
        let compact = draw(&mut app, 160, 30);
        assert!(compact.contains("Glock-18 · Dropped"), "{compact}");
        assert!(compact.contains("Glock-18 · On the map"), "{compact}");
        let list = draw(&mut app, 200, 30);
        assert!(list.contains("Glock-18 · Dropped · #17"), "{list}");
        assert!(list.contains("Glock-18 · On the map · #18"), "{list}");
        input(&mut app, KeyCode::Enter).await;
        let player = draw(&mut app, 120, 22);
        assert!(field_visible(&player, "holding", "USP"), "{player}");
        assert!(!player.contains("Glock-18"), "{player}");
        input(&mut app, KeyCode::Tab).await;
        input(&mut app, KeyCode::Down).await;
        input(&mut app, KeyCode::Enter).await;
        let dropped = draw(&mut app, 120, 22);
        assert!(field_visible(&dropped, "status", "Dropped"), "{dropped}");
        assert!(
            field_visible(&dropped, "source_player", "Nova"),
            "{dropped}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn cs16_pinned_model_gets_its_name_and_type_before_slot_reuse() -> anyhow::Result<()> {
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        feed(&mut app, &ctx, 2, fixtures::full(17, 12), replay).await?;
        input(&mut app, KeyCode::Char('o')).await;
        input(&mut app, KeyCode::Enter).await;
        let (_, id, source) = app.objects.selected().unwrap();
        let before = draw(&mut app, 160, 30);
        assert!(before.contains("No model · #17"), "{before}");
        let items = fixtures::models(&[(9, "models/w_ak47.mdl"), (10, "models/w_flashbang.mdl")]);
        let pickup = [items, fixtures::with_model(17, 9)].concat();
        feed(&mut app, &ctx, 3, pickup, replay).await?;
        let card = draw(&mut app, 160, 30);
        assert!(
            card.contains("AK-47 · #17") && card.contains("models/w_ak47.mdl"),
            "{card}"
        );
        assert!(field_visible(&card, "object_type", "Item"), "{card}");
        assert_eq!(app.objects.selected().unwrap().1, id);
        input(&mut app, KeyCode::Char('h')).await;
        input(&mut app, KeyCode::Char('g')).await;
        let changes = draw(&mut app, 190, 38);
        assert!(changes.contains("Entity → Item"), "{changes}");
        feed(&mut app, &ctx, 4, fixtures::update(3, 17, None), replay).await?;
        feed(&mut app, &ctx, 5, fixtures::with_model(17, 10), replay).await?;
        let ctx = ctx.read().await;
        let new = (source.list)(&ctx).remove(0);
        assert_eq!(new.kind, "Grenade");
        assert_ne!(id, new.id);
        assert!((source.inspect)(&ctx, id).is_none());
        drop(ctx);
        let history = draw(&mut app, 190, 38);
        assert!(
            history.contains("Left view") && !history.contains("Flashbang"),
            "{history}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn cs16_exclusions_distinguish_players_from_world_items() -> anyhow::Result<()> {
    for replay in modes() {
        for (key, visible) in [('x', 2), ('X', 1)] {
            let (mut app, ctx) = viewer(replay).await?;
            feed(&mut app, &ctx, 2, fixtures::player(7, "Nova"), replay).await?;
            feed(&mut app, &ctx, 3, fixtures::player(8, "Terra"), replay).await?;
            let item = [
                fixtures::models(&[(9, "models/w_ak47.mdl")]),
                fixtures::with_model(17, 9),
            ]
            .concat();
            feed(&mut app, &ctx, 4, item, replay).await?;
            for ch in ['a', 'o', key, 'o'] {
                input(&mut app, KeyCode::Char(ch)).await;
            }
            finish_search(&mut app).await;
            assert_eq!(app.log_viewer.history.count(1), visible);
            let screen = draw(&mut app, 210, 30);
            assert!(
                screen.contains("AK-47 · #17") && !screen.contains("Nova"),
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
async fn cs16_group_expands_position_changes_and_kill_targets_victim_byte() -> anyhow::Result<()> {
    for replay in modes() {
        let (mut app, ctx) = viewer(replay).await?;
        feed(&mut app, &ctx, 2, fixtures::full(7, 8), replay).await?;
        feed(&mut app, &ctx, 3, fixtures::update(2, 7, Some(12)), replay).await?;
        feed(&mut app, &ctx, 4, fixtures::update(3, 7, Some(16)), replay).await?;
        input(&mut app, KeyCode::Char('a')).await;
        input(&mut app, KeyCode::End).await;
        let screen = draw(&mut app, 200, 30);
        assert!(screen.contains("MOVEMENT ×2"), "{screen}");
        input(&mut app, KeyCode::Enter).await;
        let expanded = draw(&mut app, 200, 30);
        assert!(
            expanded.contains("(12.0, 0.0, 0.0)") && expanded.contains("(16.0, 0.0, 0.0)"),
            "{expanded}"
        );
        input(&mut app, KeyCode::Esc).await;
        let mut kill = vec![92, 7, 7, 8, 1];
        kill.extend(b"usp\0");
        feed(&mut app, &ctx, 5, kill, replay).await?;
        input(&mut app, KeyCode::End).await;
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("commands/0/DeathMsg/victim")
        );
        assert!(highlighted(&mut app, MATCH_BG).contains("08"));
    }
    Ok(())
}
