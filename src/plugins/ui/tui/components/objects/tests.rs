use super::*;
use crate::plugins::ui::tui::traits::UIComponent;
use crossterm::event::KeyModifiers;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::{Value, json};

type World = BTreeMap<u64, Value>;

fn browser() -> Objects {
    let mut ctx = CtxMap::default();
    ctx.insert(World::from([
        (11, json!({"name":"Keeper", "stats":{"hp": 70}, "x": 1})),
        (22, json!({"name":"Silver key", "amount": 1})),
    ]));
    let source = ObjectSource {
        type_label: |_, _| None,
        is_id: |key, id| key == "id" && id != 0,
        list: |ctx| {
            ctx.get::<World>()
                .unwrap()
                .iter()
                .map(|(&id, state)| ObjectRow {
                    id,
                    kind: if id == 22 { "Item" } else { "NPC" },
                    name: state["name"].as_str().unwrap().into(),
                    position: Some([10.0, 2.5, 0.0]),
                })
                .collect()
        },
        inspect: |ctx, id| ctx.get::<World>()?.get(&id).cloned(),
    };
    let mut objects = Objects {
        context: Arc::new(tokio::sync::RwLock::new(ctx)),
        sources: BTreeMap::from([("game", source)]),
        ..Default::default()
    };
    objects.on_focus();
    objects
}

fn update(objects: &Objects, edit: impl FnOnce(&mut World)) {
    let mut ctx = objects.context.try_write().unwrap();
    edit(ctx.get_mut::<World>().unwrap());
    if let Some(observe) = ctx.get::<ContextObserver>() {
        observe("game", &ctx);
    }
}

async fn key(objects: &mut Objects, key: KeyCode) {
    let echoes = objects
        .callback(KeyEvent::new(key, KeyModifiers::NONE))
        .await
        .unwrap();
    assert!(echoes.is_empty());
}

fn draw(objects: &mut Objects, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let frame = terminal
        .draw(|frame| objects.render(frame, frame.area(), &Default::default()))
        .unwrap();
    frame
        .buffer
        .content
        .chunks(width as usize)
        .map(|line| {
            line.iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn viewer_keeps_selection_by_id_and_filters_types_and_names() {
    let mut objects = browser();
    let screen = draw(&mut objects, 114, 16);
    for label in [
        "Object Viewer",
        "Object Observer",
        "Silver key",
        "Keeper",
        "10, 2.5, 0",
    ] {
        assert!(screen.contains(label), "{screen}");
    }
    key(&mut objects, KeyCode::Down).await;
    update(&objects, |world| {
        world.insert(1, json!({"name":"First"}));
    });
    objects.refresh();
    assert_eq!(objects.rows[objects.selected].key(), ("game", 22));
    key(&mut objects, KeyCode::Right).await;
    assert_eq!(objects.kind, Some("Item"));
    assert_eq!(objects.rows.len(), 1);
    key(&mut objects, KeyCode::Left).await;
    for ch in "/kEEp".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    assert_eq!(objects.rows.len(), 1);
    assert_eq!(objects.rows[0].object.name, "Keeper");
    key(&mut objects, KeyCode::Esc).await;
    assert_eq!(objects.rows.len(), 3);
    for query in ["0x0000000B", "0xb", "0x000000000000000b", "11"] {
        assert!(objects.rows[1].matches(&query.to_lowercase()));
    }
    assert!(!objects.rows[2].matches("16"));
    for (w, h) in [(1, 1), (12, 4), (41, 12), (80, 14), (186, 36)] {
        draw(&mut objects, w, h);
    }
}

#[tokio::test]
async fn viewer_search_opens_the_first_match_on_enter() {
    let mut objects = browser();
    key(&mut objects, KeyCode::End).await;
    for ch in "/keY".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    let screen = draw(&mut objects, 120, 16);
    assert!(
        screen.contains("1 match ") && screen.contains("Enter  View"),
        "{screen}"
    );
    assert_eq!(objects.rows[objects.selected].key(), ("game", 22));

    // Broadening the query should select the new first match.
    key(&mut objects, KeyCode::Backspace).await;
    assert_eq!(objects.rows.len(), 2);
    assert_eq!(objects.selected, 0);
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.observing && !objects.searching());
    assert_eq!(objects.pins.len(), 1);
    assert_eq!(objects.pins[objects.current].key, ("game", 11));
    key(&mut objects, KeyCode::Tab).await;
    assert_eq!(objects.search, "ke");
    assert_eq!(objects.rows[objects.selected].key(), ("game", 11));
}

#[tokio::test]
async fn viewer_search_opens_the_chosen_match_even_after_a_live_update() {
    let mut objects = browser();
    for ch in "/e".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    key(&mut objects, KeyCode::Down).await;
    assert!(objects.searching());
    assert_eq!(objects.rows[objects.selected].key(), ("game", 22));
    update(&objects, |world| {
        world.insert(1, json!({"name":"Emerald"}));
    });
    objects.refresh();
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.observing && !objects.searching());
    assert_eq!(objects.pins[objects.current].key, ("game", 22));
}

#[tokio::test]
async fn viewer_search_retries_a_busy_snapshot_before_opening_a_match() {
    let mut objects = browser();
    let context = objects.context.clone();
    let update = context.write().await;
    for ch in "/22".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    assert!(objects.selected().is_none());
    drop(update);
    // Enter can arrive before the next refresh tick.
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.observing && !objects.searching());
    assert_eq!(objects.pins[objects.current].key, ("game", 22));
}

#[tokio::test]
async fn viewer_search_stays_editable_when_there_are_no_matches() {
    let mut objects = browser();
    for ch in "/silvr".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.searching() && !objects.observing);
    assert!(objects.rows.is_empty() && objects.pins.is_empty());
    assert!(!draw(&mut objects, 120, 16).contains("Enter  View"));
    key(&mut objects, KeyCode::Backspace).await;
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.observing && !objects.searching());
    assert_eq!(objects.pins[objects.current].key, ("game", 22));
}

#[tokio::test]
async fn filters_borrow_manual_pins_and_replace_only_the_temporary_pin() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Char(' ')).await;
    objects.follow_filter(Some(("game", 11))).await;
    assert_eq!(objects.pins.len(), 1);
    objects.follow_filter(Some(("game", 22))).await;
    assert_eq!(objects.pins.len(), 2);
    assert_eq!(objects.pins[objects.current].name, "Silver key");
    objects.follow_filter(Some(("game", 44))).await;
    assert_eq!(objects.pins.len(), 2);
    assert!(!objects.pins[objects.current].visible);
    update(&objects, |world| {
        world.insert(44, json!({"name":"New arrival"}));
    });
    objects.tick();
    assert_eq!(objects.pins[objects.current].name, "New arrival");
    assert_eq!(objects.pins[objects.current].history[0].action, "Appeared");
    objects.follow_filter(None).await;
    assert_eq!(objects.pins.len(), 1);
    assert_eq!(objects.pins[objects.current].key, ("game", 11));
    assert!(!objects.pins[0].temporary);
    assert!(
        objects
            .context
            .read()
            .await
            .get::<ContextObserver>()
            .is_some()
    );
}

#[tokio::test]
async fn viewer_aligns_type_tabs_with_rows_and_resets_active_filters() {
    let mut objects = browser();
    let screen = draw(&mut objects, 141, 15);
    assert!(
        screen
            .lines()
            .any(|line| line.contains("› All") && line.contains("Keeper"))
    );
    assert!(screen.contains("View") && !screen.contains("Reset filters"));
    key(&mut objects, KeyCode::Right).await;
    for ch in "/silver".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    key(&mut objects, KeyCode::Tab).await;
    assert!(!objects.searching() && !objects.observing && objects.pins.is_empty());
    let filtered = draw(&mut objects, 141, 15);
    assert!(filtered.contains("Reset filters") && !filtered.contains("Keeper"));
    key(&mut objects, KeyCode::Char('C')).await;
    assert_eq!(objects.kind, None);
    assert!(objects.search.is_empty());
    assert_eq!(objects.rows.len(), 2);
    assert!(!draw(&mut objects, 141, 15).contains("Reset filters"));
}

#[tokio::test]
async fn tabs_share_one_row_inside_the_frame_and_keep_the_pin_count_distinct() {
    use crate::plugins::ui::tui::theme::{FOCUS_BG, HEADER_BG, PIN_FG};

    let mut objects = browser();
    key(&mut objects, KeyCode::Char(' ')).await;
    let mut terminal = Terminal::new(TestBackend::new(125, 18)).unwrap();
    for (viewer, observer) in [(FOCUS_BG, HEADER_BG), (HEADER_BG, FOCUS_BG)] {
        let frame = terminal
            .draw(|frame| objects.render(frame, frame.area(), &Default::default()))
            .unwrap();
        let lines = frame
            .buffer
            .content
            .chunks(125)
            .take(2)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        assert!(lines[0].starts_with('╭') && !lines[0].contains("Object"));
        assert!(!lines[1].contains('╭'));
        for (text, color) in [
            ("Object Viewer", viewer),
            ("Object Observer", observer),
            ("1", PIN_FG),
            ("Excluded", HEADER_BG),
        ] {
            let (prefix, _) = lines[1].split_once(text).unwrap();
            assert_eq!(frame.buffer[(prefix.chars().count() as u16, 1)].bg, color);
        }
        key(&mut objects, KeyCode::Tab).await;
    }
    let compact = draw(&mut objects, 60, 12);
    assert!(compact.contains("Object Viewer") && compact.contains("Object Observer"));
    assert!(compact.contains("Keeper"));
}

#[tokio::test]
async fn observer_highlights_the_current_type_and_name_and_warns_only_for_active_exclusions() {
    use crate::plugins::ui::tui::theme::{
        EXCLUDED_BG, EXCLUDED_FG, HEADER_FG, PANEL_BG, object_style,
    };

    let mut objects = browser();
    let mut terminal = Terminal::new(TestBackend::new(125, 18)).unwrap();
    let mut colors = |objects: &mut Objects, line: usize, text: &str| {
        let frame = terminal
            .draw(|frame| objects.render(frame, frame.area(), &Default::default()))
            .unwrap();
        let row = frame.buffer.content.chunks(125).nth(line).unwrap();
        let line = row.iter().map(|cell| cell.symbol()).collect::<String>();
        let (prefix, _) = line.split_once(text).unwrap();
        let cell = &row[prefix.chars().count()];
        (cell.fg, cell.bg)
    };
    key(&mut objects, KeyCode::Char(' ')).await;
    key(&mut objects, KeyCode::Down).await;
    key(&mut objects, KeyCode::Char('x')).await;
    assert_eq!(
        colors(&mut objects, 1, "Excluded"),
        (EXCLUDED_FG, EXCLUDED_BG)
    );
    key(&mut objects, KeyCode::Tab).await;
    assert_eq!(
        colors(&mut objects, 1, "Excluded"),
        (EXCLUDED_FG, EXCLUDED_BG)
    );
    assert_eq!(
        colors(&mut objects, 2, "NPC"),
        (PANEL_BG, object_style("NPC", true).bg.unwrap())
    );
    assert_eq!(colors(&mut objects, 2, "Keeper"), (PANEL_BG, HEADER_FG));
    key(&mut objects, KeyCode::Char('e')).await;
    assert_eq!(colors(&mut objects, 1, "Excluded"), (PANEL_BG, EXCLUDED_FG));
    key(&mut objects, KeyCode::Enter).await;
    assert_eq!(colors(&mut objects, 1, "Excluded").0, HEADER_FG);
}

#[tokio::test]
async fn filter_hints_follow_the_selected_object_in_both_tabs() {
    let mut objects = browser();
    assert!(draw(&mut objects, 60, 12).contains("F  Filter packets"));
    objects.follow_filter(Some(("game", 11))).await;
    for _ in 0..2 {
        let screen = draw(&mut objects, 125, 18);
        assert!(screen.contains("F  Clear filter") && !screen.contains("Reset filter"));
        key(&mut objects, KeyCode::Tab).await;
    }
    key(&mut objects, KeyCode::Down).await;
    assert!(draw(&mut objects, 125, 18).contains("F  Filter packets"));
    key(&mut objects, KeyCode::Enter).await;
    assert!(draw(&mut objects, 125, 18).contains("F  Filter packets"));
    key(&mut objects, KeyCode::Left).await;
    assert!(draw(&mut objects, 125, 18).contains("F  Clear filter"));
    key(&mut objects, KeyCode::Tab).await;
    for ch in "/absent".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    key(&mut objects, KeyCode::Enter).await;
    let screen = draw(&mut objects, 125, 18);
    assert!(!screen.contains("F  Filter packets") && !screen.contains("F  Clear filter"));
}

#[tokio::test]
async fn history_preserves_the_visible_change_until_home_resumes_tracking() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Enter).await;
    for x in 2..=30 {
        update(&objects, |world| {
            world.get_mut(&11).unwrap()["x"] = x.into()
        });
    }
    objects.tick();
    draw(&mut objects, 125, 16);
    let wheel = MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: objects.history_area.x + 1,
        row: objects.history_area.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    objects.mouse(wheel);
    assert_eq!(objects.pins[0].history_scroll, 3);
    key(&mut objects, KeyCode::Down).await;
    assert_eq!(objects.pins[0].history_scroll, 4);
    let first = objects.pins[0].history[4].text.clone();
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["x"] = 31.into()
    });
    objects.tick();
    let pin = &objects.pins[0];
    assert_eq!(pin.history[pin.history_scroll].text, first);
    key(&mut objects, KeyCode::End).await;
    assert_eq!(objects.pins[0].history_scroll, 30);
    key(&mut objects, KeyCode::PageUp).await;
    assert_eq!(objects.pins[0].history_scroll, 30 - objects.page);
    key(&mut objects, KeyCode::Home).await;
    assert_eq!(objects.pins[0].history_scroll, 0);
    assert!(draw(&mut objects, 125, 16).contains("30 → 31"));
    key(&mut objects, KeyCode::Tab).await;
    draw(&mut objects, 125, 16);
    objects.mouse(wheel);
    assert_eq!(objects.selected, 1);
    key(&mut objects, KeyCode::Tab).await;
    assert_eq!(objects.pane, Pane::History);
    key(&mut objects, KeyCode::Enter).await;
    assert_eq!(objects.pane, Pane::State);
    assert!(draw(&mut objects, 60, 16).contains("Current state"));
    key(&mut objects, KeyCode::Enter).await;
    assert!(draw(&mut objects, 60, 16).contains("History"));
}

#[tokio::test]
async fn observer_groups_by_sample_and_filters_exact_paths_including_removed_fields() {
    let mut objects = browser();
    objects.activity_sources.insert("game");
    key(&mut objects, KeyCode::Enter).await;
    for x in 2..=3 {
        update(&objects, |world| {
            let obj = world.get_mut(&11).unwrap();
            obj["x"] = x.into();
            obj["stats"]["hp"] = (70 - x).into();
            obj["stats"]["x"] = (10 + x).into();
        });
    }
    objects.tick();
    key(&mut objects, KeyCode::Char('h')).await;
    let screen = draw(&mut objects, 164, 23);
    assert_eq!(screen.matches("▸ 3 changes").count(), 2, "{screen}");
    key(&mut objects, KeyCode::Char('g')).await;
    let screen = draw(&mut objects, 164, 23);
    assert!(screen.contains("▾ 3 changes") && screen.contains("68 → 67"));
    key(&mut objects, KeyCode::Down).await;
    key(&mut objects, KeyCode::Char('g')).await;
    assert_eq!(objects.pins[0].rows().count(), 3);
    key(&mut objects, KeyCode::Enter).await;
    let index = objects.pins[0]
        .fields
        .iter()
        .position(|f| f.path == "x")
        .unwrap();
    for _ in 0..index {
        key(&mut objects, KeyCode::Down).await;
    }
    key(&mut objects, KeyCode::Char('/')).await;
    update(&objects, |world| {
        let obj = world.get_mut(&11).unwrap();
        obj["stats"]["x"] = 20.into();
        obj.as_object_mut().unwrap().remove("x");
    });
    objects.tick();
    let screen = draw(&mut objects, 164, 23);
    assert!(screen.contains("History · x") && screen.contains("3 → —"));
    let rows = objects.pins[0]
        .rows()
        .map(|(c, _)| c.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(rows, ["3 → —", "2 → 3", "1 → 2"]);
    key(&mut objects, KeyCode::Esc).await;
    assert!(objects.opened && objects.pins[0].field_filter.is_none());
    key(&mut objects, KeyCode::Char('h')).await;
    assert!(objects.pins[0].show_events);
}

#[tokio::test]
async fn observer_formats_floats_without_losing_changes_or_integer_precision() {
    let mut objects = browser();
    let guid = 0xF130_003B_AA00_D6A3_u64;
    let x = 10264.4_f32;
    update(&objects, |world| {
        world.insert(
            11,
            json!({"guid":guid,"position":{"x":x},"precise":1.23456789012345}),
        );
    });
    key(&mut objects, KeyCode::Enter).await;
    let screen = draw(&mut objects, 165, 20);
    assert!(screen.contains(&guid.to_string()));
    assert!(screen.contains("1.23456789012345"));
    assert!(screen.contains("position.x") && !screen.contains("10264.400390625"));
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["position"]["x"] = x.next_up().into();
    });
    objects.tick();
    let change = &objects.pins[0].history[0];
    assert_eq!(change.path, "position.x");
    assert_eq!(change.text, format!("10264.4 → {:?}", x.next_up()));
}

#[tokio::test]
async fn long_state_scrolls_immediately_and_each_pane_keeps_its_position() {
    let mut objects = browser();
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["values"] = json!((0..54).collect::<Vec<_>>());
    });
    key(&mut objects, KeyCode::Enter).await;
    let screen = draw(&mut objects, 150, 25);
    assert!(screen.contains("Focus history") && screen.contains("Scroll state"));
    key(&mut objects, KeyCode::Down).await;
    assert_eq!(objects.field_scroll, 1);
    key(&mut objects, KeyCode::End).await;
    assert!(draw(&mut objects, 150, 25).contains("values[53]"));
    let last = objects.field_scroll;
    key(&mut objects, KeyCode::Enter).await;
    let screen = draw(&mut objects, 150, 25);
    assert!(screen.contains("Focus state") && screen.contains("Scroll history"));
    key(&mut objects, KeyCode::Home).await;
    assert_eq!(objects.field_scroll, last);
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: objects.fields_area.x + 1,
        row: objects.fields_area.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    objects.mouse(click);
    assert_eq!(objects.pane, Pane::State);
    objects.mouse(MouseEvent {
        kind: MouseEventKind::ScrollUp,
        ..click
    });
    assert_eq!(objects.field_scroll, last + 1 - objects.page - 3);
    key(&mut objects, KeyCode::PageUp).await;
    assert_eq!(objects.field_scroll, last + 1 - 2 * objects.page - 3);
    assert_eq!(objects.pins[0].history_scroll, 0);
    key(&mut objects, KeyCode::Home).await;
    assert_eq!(objects.field_scroll, 0);
}

#[tokio::test]
async fn settings_mark_changed_values_at_constant_intensity_until_expiry() {
    use crate::plugins::ui::tui::settings::{Settings, Theme};
    use ratatui::style::{Color, Modifier};
    let mut objects = browser();
    key(&mut objects, KeyCode::Enter).await;
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["stats"]["hp"] = 55.into()
    });
    objects.tick();
    let mut settings = Settings::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 20)).unwrap();
    let mut field = |age, settings: &Settings| {
        let hp = objects.pins[0]
            .fields
            .iter_mut()
            .find(|f| f.path == "stats.hp")
            .unwrap();
        hp.changed = Some(Instant::now() - Duration::from_millis(age));
        let frame = terminal
            .draw(|frame| {
                objects.render(frame, frame.area(), settings);
                let area = frame.area();
                settings.general.theme.apply(frame.buffer_mut(), area);
            })
            .unwrap();
        // The same path also appears in History next to a timestamp.
        let state = objects.fields_area;
        let row = frame
            .buffer
            .content
            .chunks(120)
            .map(|row| &row[usize::from(state.left())..usize::from(state.right())])
            .find(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .contains("stats.hp")
            })
            .unwrap();
        let cell = row.iter().find(|c| c.symbol() == "5").unwrap();
        (
            row.iter().any(|c| c.symbol() == "*"),
            cell.fg,
            cell.modifier,
        )
    };
    let fresh = field(0, &settings);
    assert!(!fresh.0);
    assert_ne!(fresh.1, field(1800, &settings).1);
    assert_eq!(field(3000, &settings).1, Color::White);
    settings.object_observer.highlight_animation = false;
    settings.object_observer.highlight_duration_ms = 10000;
    settings.object_observer.change_markers = true;
    let later = field(6000, &settings);
    assert!(later.0);
    assert_eq!(later.1, field(0, &settings).1);
    assert!(!field(10000, &settings).0);
    settings.general.theme = Theme::Monochrome;
    let changed = field(500, &settings);
    assert!(changed.0 && changed.2.contains(Modifier::UNDERLINED));
    settings.object_observer.highlight_duration_ms = 0;
    assert!(!field(0, &settings).0);
}

#[tokio::test]
async fn all_pins_follow_changes_between_frames_while_closed() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Char(' ')).await;
    key(&mut objects, KeyCode::Down).await;
    key(&mut objects, KeyCode::Enter).await;
    assert_eq!(objects.pins.len(), 2);
    key(&mut objects, KeyCode::Esc).await;
    assert!(!objects.opened);
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["stats"]["hp"] = 55.into();
        world.remove(&22);
    });
    update(&objects, |_| {});
    update(&objects, |world| {
        world.insert(22, json!({"name":"New key", "amount":2}));
    });
    objects.tick();
    let first = &objects.pins[0];
    assert_eq!(first.history.len(), 2);
    assert_eq!(first.history[0].path, "stats.hp");
    assert_eq!(first.history[0].text, "70 → 55");
    assert_eq!(
        first.fields.iter().filter(|f| f.changed.is_some()).count(),
        1
    );
    assert_eq!(objects.pins[1].history.len(), 3);
    objects.on_focus();
    let screen = draw(&mut objects, 120, 16);
    for label in ["Returned", "Removed", "New key", "Current state"] {
        assert!(screen.contains(label), "{screen}");
    }
    key(&mut objects, KeyCode::Left).await;
    assert!(
        draw(&mut objects, 120, 16)
            .lines()
            .any(|line| line.contains("stats.hp") && line.contains("70 → 55"))
    );
    for _ in 0..2 {
        key(&mut objects, KeyCode::Char(' ')).await;
    }
    assert!(
        objects
            .context
            .read()
            .await
            .get::<ContextObserver>()
            .is_none()
    );
    assert!(draw(&mut objects, 120, 16).contains("Pin an object"));
}

#[tokio::test]
async fn slow_frames_keep_the_latest_state_and_report_skipped_updates() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Enter).await;
    for x in 2..=80 {
        update(&objects, |world| {
            world.get_mut(&11).unwrap()["x"] = x.into()
        });
    }
    objects.tick();
    let pin = &objects.pins[0];
    assert_eq!(pin.history[0].text, "79 → 80");
    assert!(pin.history.iter().any(|entry| entry.action == "Gap"));
    for x in 81..=400 {
        update(&objects, |world| {
            world.get_mut(&11).unwrap()["x"] = x.into()
        });
        objects.tick();
    }
    let pin = &objects.pins[0];
    assert_eq!(pin.history.len(), 256);
    assert_eq!(pin.history[0].text, "399 → 400");
}

#[tokio::test]
async fn equal_ids_on_different_connections_do_not_share_pins() {
    let mut objects = browser();
    objects.sources.insert("other", objects.sources["game"]);
    objects.refresh();
    key(&mut objects, KeyCode::Char(' ')).await;
    objects.selected = 2;
    key(&mut objects, KeyCode::Char(' ')).await;
    update(&objects, |world| {
        world.remove(&11);
    });
    objects.tick();
    assert!(!objects.pins[0].visible);
    assert!(objects.pins[1].visible);
    assert_eq!(objects.pins[1].history.len(), 1);
}

#[tokio::test]
async fn event_history_is_bounded_independently_of_raw_changes_and_keeps_its_anchor() {
    let mut objects = browser();
    objects.activity_sources.insert("game");
    key(&mut objects, KeyCode::Enter).await;
    objects.tick();
    let mut event = Activity {
        kind: "PICKUP",
        transition: crate::client::ActivityTransition::Other,
        text: String::new(),
        path: "item".into(),
        details: &[],
        objects: vec![11],
        object_types: std::borrow::Cow::Borrowed(&["NPC"]),
        ..Default::default()
    };
    for n in 0..300 {
        event.text = format!("Key {n}");
        objects.record("game", "12:00:00", &event);
        update(&objects, |world| {
            world.get_mut(&11).unwrap()["x"] = (n + 2).into()
        });
        objects.tick();
    }
    assert_eq!(objects.pins[0].entries().len(), 256);
    assert_eq!(objects.pins[0].history.len(), 256);
    assert_eq!(objects.pins[0].entries()[255].text, "Key 44");
    draw(&mut objects, 150, 21);
    key(&mut objects, KeyCode::Down).await;
    let pin = &objects.pins[0];
    assert_eq!(pin.history_scroll, 1);
    objects.record("other", "12:00:01", &event);
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["x"] = 310.into()
    });
    objects.tick();
    assert_eq!(objects.pins[0].history_scroll, 1);
    objects.record("game", "12:00:02", &event);
    let pin = &objects.pins[0];
    assert_eq!(pin.history_scroll, 2);
    assert_eq!(pin.entries()[2].text, "Key 298");
    key(&mut objects, KeyCode::Char('H')).await;
    assert_eq!(objects.pins[0].entries()[0].path, "x");
    assert_eq!(objects.pins[0].history_scroll, 0);
    key(&mut objects, KeyCode::Char('h')).await;
    assert_eq!(objects.pins[0].entries()[0].action, "PICKUP");
}

#[tokio::test]
async fn exclude_pauses_the_pin_and_restores_it_even_after_the_object_leaves() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Enter).await;
    key(&mut objects, KeyCode::Char('x')).await;
    assert!(objects.pins.is_empty());
    assert_eq!(objects.paused[0].name, "Keeper");
    assert!(
        objects
            .context
            .read()
            .await
            .get::<ContextObserver>()
            .is_none()
    );
    assert!(draw(&mut objects, 114, 16).contains("Pins paused"));
    update(&objects, |world| {
        world.remove(&11);
    });
    key(&mut objects, KeyCode::Char('e')).await;
    let screen = draw(&mut objects, 114, 16);
    for label in ["Excluded", "Keeper", "0x0000000B", "NPC", "Restore", "game"] {
        assert!(screen.contains(label), "{screen}");
    }
    assert!(objects.selected().is_none());
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.observing && !objects.show_excluded);
    assert_eq!(objects.pins[0].key, ("game", 11));
    assert!(!objects.pins[0].visible);
    assert!(
        objects
            .context
            .read()
            .await
            .get::<ContextObserver>()
            .is_some()
    );
    update(&objects, |world| {
        world.insert(11, json!({"name":"Keeper", "x": 2}));
    });
    objects.tick();
    assert_eq!(objects.pins[0].history[0].action, "Returned");
}

#[tokio::test]
async fn excluding_a_type_covers_later_arrivals_and_preserves_individual_rules() {
    let mut objects = browser();
    key(&mut objects, KeyCode::Char('x')).await;
    assert_eq!(objects.rows[0].object.name, "Silver key");
    update(&objects, |world| {
        world.insert(33, json!({"name":"Guard"}));
    });
    objects.refresh();
    key(&mut objects, KeyCode::End).await;
    key(&mut objects, KeyCode::Char('X')).await;
    assert_eq!(objects.exclusions.len(), 2);
    assert!(!objects.exclusions.hides(("other", 11), "NPC"));
    update(&objects, |world| {
        world.insert(44, json!({"name":"New guard"}));
    });
    objects.refresh();
    assert_eq!(objects.rows.len(), 1);
    assert_eq!(objects.kinds, [("Item", 1)]);
    key(&mut objects, KeyCode::Char('e')).await;
    let screen = draw(&mut objects, 115, 16);
    assert!(screen.contains("All IDs") && screen.contains("Keeper"));
    key(&mut objects, KeyCode::Enter).await;
    assert!(objects.show_excluded);
    assert_eq!(objects.rows.len(), 3);
    assert!(objects.rows.iter().all(|row| row.object.id != 11));
    key(&mut objects, KeyCode::Char('c')).await;
    assert!(objects.exclusions.is_empty() && !objects.show_excluded);
    assert_eq!(objects.rows.len(), 4);
    for ch in "/exX".chars() {
        key(&mut objects, KeyCode::Char(ch)).await;
    }
    assert_eq!(objects.search, "exX");
    assert!(objects.exclusions.is_empty() && !objects.show_excluded);
}

#[cfg(feature = "oa")]
impl Objects {
    pub fn test_source(&mut self, label: ServerLabel, source: ObjectSource) {
        self.sources.insert(label, source);
    }
}

#[tokio::test]
async fn observer_uses_space_for_long_paths_and_shows_clipped_selection_across_panes() {
    let mut objects = browser();
    let path = "modifiers.max_defense_chance_increase";
    update(&objects, |world| {
        world.insert(
            11,
            json!({"modifiers":{"max_defense_chance_increase":45,"max_poison_resistance":70}}),
        );
    });
    key(&mut objects, KeyCode::Enter).await;
    objects.pane = Pane::State;
    let screen = draw(&mut objects, 165, 20);
    assert!(
        screen.lines().any(|l| l.contains(path) && l.contains("45")),
        "{screen}"
    );
    assert!(
        screen.contains("modifiers.max_poison_resistance"),
        "{screen}"
    );
    let narrow = draw(&mut objects, 90, 16);
    assert!(narrow.contains(path) && narrow.contains("45"), "{narrow}");
    key(&mut objects, KeyCode::Char('/')).await;
    assert_eq!(objects.pins[0].field_filter.as_deref(), Some(path));
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["modifiers"]["max_defense_chance_increase"] = 50.into();
    });
    objects.tick();
    let history = draw(&mut objects, 165, 20);
    assert!(
        history
            .lines()
            .any(|l| l.contains(path) && l.contains("45 → 50")),
        "{history}"
    );
    let narrow = draw(&mut objects, 90, 20);
    assert!(narrow.lines().nth(3).unwrap().contains(path), "{narrow}");
    assert!(narrow.contains("45 → 50"), "{narrow}");
}

#[tokio::test]
async fn wrapped_paths_keep_all_segments_and_map_clicks_and_pages_to_fields() {
    let mut objects = browser();
    update(&objects, |world| {
        world.insert(
            11,
            json!({
                "modifiers": {
                    "max_defense_chance_increase":45,
                    "max_poison_resistance":70,
                    "lower_mana_cost":5,
                },
                "items":(0..20).collect::<Vec<_>>(),
            }),
        );
    });
    key(&mut objects, KeyCode::Enter).await;
    objects.pane = Pane::State;
    let screen = draw(&mut objects, 90, 20);
    assert!(
        !screen.contains("…fiers") && screen.contains("modifiers.max_poison_"),
        "{screen}"
    );
    let continuation = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("resistance"))
        .unwrap()
        .0;
    assert!(
        screen
            .lines()
            .take(continuation)
            .any(|line| line.contains("max_poison_") && line.contains("70")),
        "{screen}"
    );
    objects.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: objects.fields_area.x + 2,
        row: continuation as u16,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(
        objects.pins[0].fields[objects.field_scroll].path,
        "modifiers.max_poison_resistance"
    );
    key(&mut objects, KeyCode::Home).await;
    let page = objects.page;
    let last = objects.field_rows.at_line(page - 1).unwrap();
    assert!(last + 1 < page);
    key(&mut objects, KeyCode::PageDown).await;
    assert_eq!(objects.field_scroll, last + 1);
    draw(&mut objects, 90, 20);
    key(&mut objects, KeyCode::PageUp).await;
    assert_eq!(objects.field_scroll, 0);
}

#[tokio::test]
async fn long_values_wrap_in_their_own_column_and_keep_the_field_clickable() {
    let mut objects = browser();
    let hue = "Skin tone (palette 1002, partial tint)";
    update(&objects, |world| {
        world.insert(
            11,
            json!({
                "serial":167840, "hue_name":hue, "female":false,
                "modifiers":{"max_defense_chance_increase":45}
            }),
        );
    });
    key(&mut objects, KeyCode::Enter).await;
    objects.pane = Pane::State;
    let screen = draw(&mut objects, 165, 21);
    let lines = screen.lines().collect::<Vec<_>>();
    let row = lines
        .iter()
        .position(|line| line.contains("hue_name"))
        .unwrap();
    assert!(lines[row].contains("Skin tone (palette 1002,"), "{screen}");
    assert!(lines[row + 1].contains("partial tint)"), "{screen}");
    assert_eq!(
        lines[row].find("Skin tone"),
        lines[row + 1].find("partial tint)")
    );
    assert!(lines[row + 2].contains("female") && lines[row + 2].contains("false"));
    objects.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: objects.fields_area.right() - 3,
        row: row as u16 + 1,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(
        objects.pins[0].fields[objects.field_scroll].path,
        "hue_name"
    );
    key(&mut objects, KeyCode::Char('/')).await;
    update(&objects, |world| {
        world.get_mut(&11).unwrap()["hue_name"] = "Skin tone (palette 1003, full tint)".into();
    });
    objects.tick();
    let screen = draw(&mut objects, 165, 21);
    assert!(screen.contains("History · hue_name"), "{screen}");
    assert!(
        screen.contains("partial tint) →") && screen.contains("1003, full tint)"),
        "{screen}"
    );
    assert_eq!(objects.pins[0].field_filter.as_deref(), Some("hue_name"));
    assert!(objects.history_rows.height(0) > 1);
    let wide = draw(&mut objects, 225, 21);
    assert!(
        wide.contains("Skin tone (palette 1003, full tint)"),
        "{wide}"
    );
    assert_eq!(objects.field_rows.height(1), 1);
}

#[tokio::test]
async fn values_taller_than_the_pane_can_be_read_before_moving_to_the_next_field() {
    let mut objects = browser();
    let text = (1..=16)
        .map(|i| format!("part-{i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    update(&objects, |world| {
        world.insert(11, json!({"description":text, "amount":75}));
    });
    key(&mut objects, KeyCode::Enter).await;
    let first = draw(&mut objects, 100, 13);
    assert_eq!(objects.pane, Pane::State);
    assert!(
        first.contains("part-01") && !first.contains("part-16"),
        "{first}"
    );
    key(&mut objects, KeyCode::Down).await;
    let second = draw(&mut objects, 100, 13);
    assert!(
        !second.contains("part-01") && second.contains("part-02"),
        "{second}"
    );
    assert_eq!(objects.field_scroll, 0);
    draw(&mut objects, 30, 12);
    draw(&mut objects, 185, 34);
    assert_eq!(draw(&mut objects, 100, 13), second);
    let remaining = 16 - objects.page - 1;
    for _ in 0..remaining.div_ceil(objects.page) {
        key(&mut objects, KeyCode::PageDown).await;
    }
    let bottom = draw(&mut objects, 100, 13);
    assert!(
        bottom.contains("description") && bottom.contains("part-16"),
        "{bottom}"
    );
    assert_eq!(objects.field_scroll, 0);
    key(&mut objects, KeyCode::Down).await;
    assert_eq!(objects.field_scroll, 1);
    key(&mut objects, KeyCode::Home).await;
    draw(&mut objects, 100, 13);
    key(&mut objects, KeyCode::PageDown).await;
    key(&mut objects, KeyCode::PageUp).await;
    assert!(draw(&mut objects, 100, 13).contains("part-01"));
    key(&mut objects, KeyCode::Down).await;
    key(&mut objects, KeyCode::Home).await;
    assert!(draw(&mut objects, 100, 13).contains("part-01"));
    key(&mut objects, KeyCode::End).await;
    assert!(draw(&mut objects, 100, 13).contains("amount"));
    assert_eq!(objects.field_scroll, 1);
    let resized = draw(&mut objects, 185, 34);
    assert!(
        resized.contains("part-01") && resized.contains("part-16"),
        "{resized}"
    );
}

mod timeline {
    use super::*;
    use crate::client::objects::PacketObjects;
    use crate::plugins::ui::tui::components::app::OutputItem;
    use crate::plugins::ui::tui::components::log_viewer::{LogViewer, TimeRange};

    async fn record(objects: &mut Objects, log: &mut LogViewer, ms: i64, id: u64) {
        let mut packet = Packet::default();
        packet.set_json(json!({"id":id}).to_string());
        let activity = PacketActivity {
            events: vec![Activity {
                kind: "UPDATE",
                text: format!("At {ms}"),
                objects: vec![id],
                ..Default::default()
            }],
            ..Default::default()
        };
        let frame = PacketObjects::capture(
            objects.sources["game"],
            None,
            &packet,
            activity,
            &objects.context,
        )
        .await;
        log.push(objects, "game", ms, OutputItem::Packet(packet), Some(frame))
            .await;
    }

    async fn finish(objects: &mut Objects, log: &LogViewer) {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                objects.sync_range(log);
                if objects
                    .timeline
                    .as_ref()
                    .is_none_or(|t| t.pending.is_none())
                {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(objects.timeline.as_ref().is_none_or(|t| t.error.is_none()));
    }

    #[tokio::test]
    async fn time_range_preserves_removed_rows_and_historical_pins_while_live_keeps_running() {
        let mut objects = browser();
        let mut log = LogViewer::default();
        objects.activity_sources.insert("game");
        key(&mut objects, KeyCode::Char(' ')).await;
        record(&mut objects, &mut log, 1, 11).await;
        record(&mut objects, &mut log, 2, 22).await;
        for hp in [45, 28] {
            update(&objects, |world| {
                world.get_mut(&11).unwrap()["stats"]["hp"] = hp.into()
            });
            record(&mut objects, &mut log, 3, 11).await;
        }
        update(&objects, |world| {
            world.remove(&11);
        });
        record(&mut objects, &mut log, 4, 11).await;
        update(&objects, |world| {
            world.insert(11, json!({"name":"Future", "stats":{"hp":100}}));
        });
        record(&mut objects, &mut log, 5, 11).await;
        log.set_range(Some(TimeRange { start: 3, end: 4 }));
        finish(&mut objects, &log).await;
        let screen = draw(&mut objects, 125, 22);
        assert!(
            screen.contains(" TIME ") && screen.contains("Keeper"),
            "{screen}"
        );
        assert!(!screen.contains("Future") && !screen.contains("Silver key"));
        assert_eq!(objects.rows.len(), 1);
        let pin = &objects.pins[0];
        assert!(!pin.visible);
        assert_eq!(pin.history.len(), 3);
        assert_eq!(pin.history[0].action, "Removed");
        assert_eq!(pin.history[1].text, "45 → 28");
        assert_eq!(pin.history[2].text, "70 → 45");
        assert_eq!(pin.entries().len(), 3);
        assert_eq!(pin.entries()[0].text, "At 4");
        assert_eq!(pin.entries()[2].text, "At 3");

        update(&objects, |world| {
            world.get_mut(&11).unwrap()["stats"]["hp"] = 99.into()
        });
        record(&mut objects, &mut log, 6, 11).await;
        objects.tick();
        finish(&mut objects, &log).await;
        assert_eq!(objects.pins[0].name, "Keeper");
        assert_eq!(objects.pins[0].history.len(), 3);
        log.set_range(None);
        finish(&mut objects, &log).await;
        assert_eq!(objects.rows.len(), 2);
        let pin = &objects.pins[0];
        assert_eq!(pin.name, "Future");
        assert_eq!(pin.history[0].text, "100 → 99");
        assert_eq!(pin.entries()[0].text, "At 6");
    }

    #[tokio::test]
    async fn pin_after_removal_uses_the_pre_range_state_until_a_session_boundary() {
        let mut objects = browser();
        let mut log = LogViewer::default();
        record(&mut objects, &mut log, 1, 11).await;
        update(&objects, |world| {
            world.remove(&11);
        });
        record(&mut objects, &mut log, 2, 11).await;
        log.set_range(Some(TimeRange { start: 2, end: 2 }));
        finish(&mut objects, &log).await;
        assert_eq!(objects.rows[0].object.name, "Keeper");
        key(&mut objects, KeyCode::Enter).await;
        finish(&mut objects, &log).await;
        assert!(objects.observing);
        let pin = &objects.pins[0];
        assert_eq!(pin.history.len(), 1);
        assert_eq!(pin.history[0].action, "Removed");
        assert!(
            pin.fields
                .iter()
                .any(|f| f.path == "stats.hp" && f.value == "70")
        );

        log.history.reset_session("game");
        record(&mut objects, &mut log, 3, 11).await;
        log.set_range(Some(TimeRange { start: 3, end: 3 }));
        finish(&mut objects, &log).await;
        assert!(objects.rows[0].object.name.is_empty());
        assert!(objects.pins[0].fields.is_empty());
        assert!(objects.pins[0].history.is_empty());
    }

    #[tokio::test]
    async fn changing_ranges_discards_stale_results_and_tracks_new_in_range_rows() {
        let mut objects = browser();
        let mut log = LogViewer::default();
        record(&mut objects, &mut log, 1, 11).await;
        log.set_range(Some(TimeRange { start: 1, end: 1 }));
        objects.sync_range(&log);
        log.set_range(Some(TimeRange { start: 2, end: 3 }));
        finish(&mut objects, &log).await;
        assert!(objects.rows.is_empty());
        record(&mut objects, &mut log, 3, 22).await;
        record(&mut objects, &mut log, 4, 11).await;
        finish(&mut objects, &log).await;
        assert_eq!(objects.rows.len(), 1);
        assert_eq!(objects.rows[0].key(), ("game", 22));
        key(&mut objects, KeyCode::Enter).await;
        finish(&mut objects, &log).await;
        let screen = draw(&mut objects, 125, 22);
        assert!(
            screen.contains("At range end") && !screen.contains("● Live"),
            "{screen}"
        );
    }
}
