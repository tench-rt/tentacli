use super::*;

async fn check_section(app: &mut App, heading: &str) {
    input(app, KeyCode::F(1)).await;
    let screen = draw(app, 68, 16);
    assert!(screen.contains(&format!("› {heading}")), "{screen}");
    input(app, KeyCode::Esc).await;
    assert!(app.help.is_none());
}

#[tokio::test]
async fn help_scrolls_resizes_and_consumes_keys_without_moving_the_log() {
    let mut app = app().await;
    add(&mut app, "no-source", "FIRST", json!({"value": 1})).await;
    add(&mut app, "no-source", "NEXT", json!({"value": 2})).await;
    input(&mut app, KeyCode::Home).await;
    let selected = app.log_viewer.selected();
    let narrow = draw(&mut app, 12, 16);
    assert!(
        narrow.lines().last().unwrap().contains("F1  Help"),
        "{narrow}"
    );
    for width in [14, 24, 40, 80, 120, 160] {
        let screen = draw(&mut app, width, 16);
        assert!(
            screen.lines().last().unwrap().contains("F1  Help"),
            "{screen}"
        );
    }
    input(&mut app, KeyCode::Char('?')).await;
    assert!(app.help.is_none());
    input(&mut app, KeyCode::F(1)).await;
    let top = draw(&mut app, 68, 16);
    assert!(top.contains("Keyboard shortcuts") && top.contains("Log Viewer"));
    assert!(!top.contains("Activity"));
    input(&mut app, KeyCode::Down).await;
    let json = draw(&mut app, 68, 16);
    assert!(json.contains("› JSON Navigator") && json.contains("Move between fields"));
    assert!(!json.contains("Resume auto-scroll"));
    input(&mut app, KeyCode::Up).await;
    assert_eq!(draw(&mut app, 68, 16), top);
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::Tab).await;
    assert!(draw(&mut app, 68, 16).contains("› HEX Viewer"));
    input(&mut app, KeyCode::Tab).await;
    let viewer = draw(&mut app, 68, 16);
    assert!(
        viewer.contains("› Object Viewer") && viewer.contains("Switch to Object Observer"),
        "{viewer}"
    );
    input(&mut app, KeyCode::PageDown).await;
    let next = draw(&mut app, 68, 16);
    assert!(
        next.contains("› Object Viewer") && next.contains("Pin or unpin"),
        "{next}"
    );
    input(&mut app, KeyCode::PageUp).await;
    assert_eq!(draw(&mut app, 68, 16), viewer);
    // These events can arrive between two terminal refreshes.
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::F(1)).await;
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::PageDown).await;
    assert_eq!(draw(&mut app, 68, 16), next);
    input(&mut app, KeyCode::End).await;
    let end = draw(&mut app, 68, 16);
    assert!(
        end.contains("F1") && end.contains("Show shortcuts"),
        "{end}"
    );
    assert!(
        end.contains("› Global") && end.contains("Quit") && !end.contains("Ctrl+S"),
        "{end}"
    );
    for (width, height) in [(12, 4), (32, 8), (40, 14), (120, 36)] {
        draw(&mut app, width, height);
    }
    input(&mut app, KeyCode::Tab).await;
    assert_eq!(draw(&mut app, 68, 16), top);
    input(&mut app, KeyCode::BackTab).await;
    assert_eq!(draw(&mut app, 68, 16), end);
    input(&mut app, KeyCode::Home).await;
    assert_eq!(draw(&mut app, 68, 16), top);
    for code in [
        KeyCode::Char('q'),
        KeyCode::Char('o'),
        KeyCode::Right,
        KeyCode::Down,
    ] {
        input(&mut app, code).await;
    }
    add(&mut app, "no-source", "LIVE", json!({"value": 3})).await;
    input(&mut app, KeyCode::Char('?')).await;
    assert!(app.help.is_some());
    input(&mut app, KeyCode::F(1)).await;
    assert!(!app.shutdown.is_cancelled() && app.help.is_none());
    assert!(!app.objects.holds_focus() && !app.json_navigator.holds_focus());
    assert_eq!(app.log_viewer.history.retained(), 3);
    assert_eq!(app.log_viewer.selected(), selected);
    let screen = draw(&mut app, 160, 24);
    assert!(
        screen.contains("LIVE") && screen.contains("\"value\": 1"),
        "{screen}"
    );
}

#[tokio::test]
async fn help_follows_focus_preserving_json_filters_and_typed_search() {
    let mut app = app().await;
    add(
        &mut app,
        game::PLUGIN_LABEL,
        "OBJECT",
        json!({ (id_field()): 42 }),
    )
    .await;
    check_section(&mut app, "Log Viewer").await;
    input(&mut app, KeyCode::Right).await;
    check_section(&mut app, "JSON Navigator").await;
    assert_eq!(app.json_navigator.selected_id(), Some(42));
    input(&mut app, KeyCode::Char('f')).await;
    let filter = Some((game::PLUGIN_LABEL, 42));
    assert_eq!(app.log_viewer.filter_target(), filter);
    input(&mut app, KeyCode::Char('o')).await;
    check_section(&mut app, "Object Viewer").await;
    input(&mut app, KeyCode::Char('/')).await;
    input(&mut app, KeyCode::Char('?')).await;
    let search = draw(&mut app, 120, 24);
    assert!(
        search.contains("/?") && search.contains("F1  Help") && !search.contains("F1/?"),
        "{search}"
    );
    check_section(&mut app, "Object search").await;
    assert_eq!(draw(&mut app, 120, 24), search);
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Tab).await;
    check_section(&mut app, "Object Observer").await;
    input(&mut app, KeyCode::Char('e')).await;
    check_section(&mut app, "Exclusions").await;
    input(&mut app, KeyCode::Char('o')).await;
    assert_eq!(app.log_viewer.filter_target(), filter);
    assert!(!app.objects.holds_focus());
}

#[tokio::test]
async fn help_does_not_confirm_a_server_choice() {
    let mut app = app().await;
    app.emit_down(ChoicesEvent(ChoiceItems(Arc::new(vec!["Realm".into()]))))
        .await
        .unwrap();
    flush(&mut app).await;
    check_section(&mut app, "Server choices").await;
    input(&mut app, KeyCode::F(1)).await;
    let screen = buffer(&mut app, 120, 32);
    let choices = center(
        screen.area,
        Constraint::Percentage(70),
        Constraint::Percentage(70),
    );
    assert_eq!(screen[(choices.x, choices.y)].fg, Group::Choices.color());
    input(&mut app, KeyCode::Enter).await;
    input(&mut app, KeyCode::F(1)).await;
    assert!(app.modal.opened() && app.help.is_none());
}

#[tokio::test]
async fn help_keeps_the_save_filename_editable() {
    use crate::plugins::utils::recording::{Recorder, Settings};
    let mut app = app().await;
    let dir = tempfile::tempdir().unwrap();
    let (recorder, worker) = Recorder::start(
        Settings {
            directory: dir.path().to_owned(),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    app.save.recorder = Some(recorder.clone());
    input(&mut app, KeyCode::F(1)).await;
    input(&mut app, KeyCode::End).await;
    input(&mut app, KeyCode::Up).await;
    let screen = buffer(&mut app, 120, 32);
    assert!(
        screen
            .content
            .iter()
            .any(|c| c.symbol() == "┏" && c.fg == Group::Save.color())
    );
    let wide = draw(&mut app, 120, 38);
    let rows = wide.lines().collect::<Vec<_>>();
    let index = |text: &str| rows.iter().position(|line| line.contains(text)).unwrap();
    assert!(index("session.ten") < index("Keyboard shortcuts"), "{wide}");
    assert!(
        index("Log Viewer") >= index("Keyboard shortcuts") + 2,
        "{wide}"
    );
    assert_eq!(index("Global") - index("Log Viewer"), 18, "{wide}");
    assert_eq!(index("Global") - index("› Save session"), 2, "{wide}");
    input(&mut app, KeyCode::Up).await;
    let time = draw(&mut app, 120, 38);
    assert_eq!(
        time.lines().position(|l| l.contains("Keyboard shortcuts")),
        Some(index("Keyboard shortcuts"))
    );
    input(&mut app, KeyCode::Down).await;
    input(&mut app, KeyCode::Enter).await;
    input(&mut app, KeyCode::Esc).await;
    assert!(!app.save.open);
    app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
        .await
        .unwrap();
    for ch in "what?".chars() {
        input(&mut app, KeyCode::Char(ch)).await;
    }
    check_section(&mut app, "Save session").await;
    input(&mut app, KeyCode::F(1)).await;
    for height in [16, 24, 32, 40] {
        let screen = draw(&mut app, 120, height);
        let (preview, _) = screen.split_once("Keyboard shortcuts").unwrap();
        assert!(
            preview.contains("File") && preview.contains("what?"),
            "{screen}"
        );
    }
    input(&mut app, KeyCode::Esc).await;
    let screen = draw(&mut app, 120, 22);
    assert!(app.save.open && screen.contains("what?") && screen.contains("F1  Help"));
    input(&mut app, KeyCode::Esc).await;
    recorder.finish(worker).await.unwrap();
}

#[tokio::test]
async fn help_highlights_only_the_selected_panel_and_leaves_global_unstyled() {
    use crate::plugins::ui::tui::theme::LIST_HIGHLIGHT_BG;
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

    let mut app = app().await;
    add(&mut app, game::PLUGIN_LABEL, "OBJECT", json!({"value": 1})).await;
    let (width, height) = (144, 34);
    let original = buffer(&mut app, width, height);
    let panels = Panels::new(
        original.area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        }),
        app.settings.saved.layout,
        Panel::Log,
        false,
        false,
    );
    let log = panels.log;
    let json = panels.details;
    let packet = original.pos_of(
        original
            .content
            .iter()
            .position(|c| c.bg == LIST_HIGHLIGHT_BG)
            .unwrap(),
    );
    let field = (json.x + 1, json.y + 1);
    let mouse = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    let check_frame = |screen: &Buffer, area: Rect, group: Group| {
        let marker = screen
            .content
            .iter()
            .find(|c| c.symbol() == "›" && c.bg == group.color());
        assert!(marker.is_some());
        let corner = &screen[(area.x, area.y)];
        assert_eq!(corner.symbol(), "┏");
        assert_eq!(corner.fg, group.color());
    };

    input(&mut app, KeyCode::F(1)).await;
    let screen = buffer(&mut app, width, height);
    check_frame(&screen, log, Group::Log);
    assert_eq!(screen[packet], original[packet]);
    assert_ne!(screen[field].fg, original[field].fg);
    let index = screen
        .content
        .iter()
        .position(|c| c.symbol() == "▌" && c.fg == Group::Json.color())
        .unwrap();
    let (x, y) = screen.pos_of(index);
    app.help
        .as_mut()
        .unwrap()
        .mouse(mouse(MouseEventKind::Down(MouseButton::Left), x + 3, y));
    let screen = buffer(&mut app, width, height);
    check_frame(&screen, json, Group::Json);
    assert_eq!(screen[(x, y)].symbol(), "›");
    assert_eq!(screen[field], original[field]);
    assert_eq!(screen[(log.x, log.y)].symbol(), "╭");
    assert_eq!(screen[packet].symbol(), original[packet].symbol());
    assert_ne!(screen[packet].fg, original[packet].fg);
    assert_ne!(screen[packet].bg, original[packet].bg);
    assert_eq!(buffer(&mut app, width, height), screen);

    app.help
        .as_mut()
        .unwrap()
        .mouse(mouse(MouseEventKind::ScrollDown, x, y));
    let screen = buffer(&mut app, width, height);
    assert_eq!(screen[(x, y)].symbol(), "▌");
    assert_eq!(screen[(x, y)].fg, Group::Json.color());
    check_frame(&screen, panels.hex, Group::Hex);
    input(&mut app, KeyCode::Down).await;
    let screen = buffer(&mut app, width, height);
    let objects = center(
        original.area,
        Constraint::Length(width * 88 / 100),
        Constraint::Percentage(80),
    );
    check_frame(&screen, objects, Group::Viewer);
    assert_ne!(screen[packet].bg, original[packet].bg);
    assert_ne!(screen[field].fg, original[field].fg);
    assert!(!app.objects.holds_focus());
    for group in [Group::Observer, Group::Search, Group::Exclusions] {
        input(&mut app, KeyCode::Down).await;
        check_frame(&buffer(&mut app, width, height), objects, group);
        assert!(!app.objects.holds_focus());
    }
    input(&mut app, KeyCode::End).await;
    let screen = buffer(&mut app, width, height);
    let popup = app.help.as_ref().unwrap().layout(original.area, objects);
    for pos in original.area.positions() {
        // The footer hides unavailable actions while help is open.
        if !popup.contains(pos) && pos.y < height - 1 {
            assert_eq!(screen[pos], original[pos], "{pos:?}");
        }
    }
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(buffer(&mut app, width, height), original);
}

#[tokio::test]
async fn help_preserves_each_tabs_page_and_keeps_all_shortcuts_reachable() {
    let mut app = app().await;
    input(&mut app, KeyCode::F(1)).await;
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::Tab).await;
    input(&mut app, KeyCode::Tab).await;
    let first = draw(&mut app, 68, 16);
    input(&mut app, KeyCode::PageDown).await;
    let second = draw(&mut app, 68, 16);
    assert_ne!(first, second);
    input(&mut app, KeyCode::Down).await;
    draw(&mut app, 68, 16);
    input(&mut app, KeyCode::Up).await;
    assert_eq!(draw(&mut app, 68, 16), second);
    for _ in 0..15 {
        input(&mut app, KeyCode::PageDown).await;
    }
    let last = draw(&mut app, 48, 14);
    assert!(last.contains("F3") && last.contains("Expand"), "{last}");
    let wide = draw(&mut app, 144, 34);
    assert!(
        wide.contains("Switch to Object Observer")
            && wide.contains("Home/End")
            && wide.contains("First/last")
    );
}
