use super::*;
use KeyCode::*;

async fn packet_app() -> App {
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("TEST".into());
    packet.set_json(json!({"rows": [{"value": 321}], "tail": 987}).to_string());
    let mut body = vec![0xab; 2048];
    body[1024] = 0xfe;
    packet.set_body(body);
    packet.metadata.offsets_info.insert(
        "rows/0/value".into(),
        MetadataValue {
            offset: 1024,
            size: 1,
        },
    );
    add_packet(&mut app, game::PLUGIN_LABEL, packet).await;
    app
}

#[test]
fn layout_fits_panels_without_overwriting_the_preferred_width() {
    let mut layout = Settings::default().layout;
    let split =
        |width, layout, panel| Panels::new(Rect::new(1, 1, width, 15), layout, panel, false, false);
    let wide = split(160, layout, Panel::Log);
    assert_eq!(
        (wide.log.width, wide.details.width, wide.hex.width),
        (64, 48, 48)
    );
    assert_eq!(wide.stats.height, 3);
    layout.log_width_percent = 65;
    let medium = split(80, layout, Panel::Hex);
    assert_eq!((medium.log.width, medium.hex.width), (48, 32));
    assert!(medium.details.is_empty());
    assert_eq!(split(200, layout, Panel::Log).log.width, 130);
    layout.adaptive = false;
    let fixed = split(60, layout, Panel::Details);
    assert_eq!(fixed.log.width, 39);
    assert!(!fixed.details.is_empty() && !fixed.hex.is_empty());
    layout.show_hex = false;
    layout.show_stats = false;
    let hidden = split(60, layout, Panel::Log);
    assert!(hidden.stats.is_empty() && hidden.hex.is_empty());
    assert_eq!((hidden.details.width, hidden.log.height), (21, 15));
}

#[tokio::test]
async fn layout_tab_reaches_each_panel_and_holds_the_packet_on_live_input() {
    let mut app = packet_app().await;
    let wide = draw(&mut app, 160, 24);
    assert!(
        wide.contains("TEST")
            && wide.contains("321")
            && wide.contains("0000: ab")
            && wide.contains("STATS"),
        "{wide}"
    );
    let medium = draw(&mut app, 82, 24);
    assert!(
        medium.contains("TEST") && medium.contains("321") && !medium.contains("0000:"),
        "{medium}"
    );
    let narrow = draw(&mut app, 48, 24);
    assert!(
        narrow.contains("TEST") && !narrow.contains("321") && !narrow.contains("0000:"),
        "{narrow}"
    );
    assert!(
        narrow.contains("Tab  Panel") && narrow.contains("F3  Expand"),
        "{narrow}"
    );
    assert!(
        medium.contains("↓") && medium.contains("↑") && !medium.contains("[DONE]"),
        "{medium}"
    );
    input(&mut app, Tab).await;
    let fields = draw(&mut app, 48, 24);
    assert!(
        fields.contains("321") && !fields.contains("TEST") && !fields.contains("0000:"),
        "{fields}"
    );
    input(&mut app, Tab).await;
    let bytes = draw(&mut app, 82, 24);
    assert!(
        bytes.contains("TEST") && bytes.contains("0400: fe") && !bytes.contains("321"),
        "{bytes}"
    );
    add(&mut app, game::PLUGIN_LABEL, "NEXT", json!({"value": 222})).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    let bytes = draw(&mut app, 48, 24);
    assert!(
        !bytes.contains("TEST") && bytes.contains("0400: fe"),
        "{bytes}"
    );
    input(&mut app, Tab).await;
    assert_eq!(app.focus, Panel::Log);
    assert!(draw(&mut app, 82, 24).contains("0400: fe"));
    input(&mut app, BackTab).await;
    assert_eq!(app.focus, Panel::Hex);
    app.key(KeyEvent::new(Tab, KeyModifiers::SHIFT))
        .await
        .unwrap();
    assert_eq!(app.focus, Panel::Details);
    keys(&mut app, &[BackTab, End]).await;
    assert_eq!(app.log_viewer.selected(), Some(1));
}

#[tokio::test]
async fn layout_receives_first_packet_while_details_are_expanded() {
    let mut app = app().await;
    keys(&mut app, &[Tab, F(3)]).await;
    draw(&mut app, 44, 13);
    add(
        &mut app,
        game::PLUGIN_LABEL,
        "FIRST",
        json!({"alpha": 15, "beta": 42}),
    )
    .await;
    add(&mut app, game::PLUGIN_LABEL, "SECOND", json!({"alpha": 18})).await;
    input(&mut app, Down).await;
    let fields = draw(&mut app, 44, 13);
    assert!(
        fields.contains(" beta ") && fields.contains("42"),
        "{fields}"
    );
    assert_eq!(app.log_viewer.selected(), Some(0));
    keys(&mut app, &[Tab, F(1)]).await;
    assert!(matches!(app.help.as_ref().unwrap().group(), Group::Hex));
    let help = draw(&mut app, 134, 28);
    for hint in ["Scroll one row", "F3", "Shift+Tab"] {
        assert!(help.contains(hint), "{help}");
    }
    keys(&mut app, &[Esc, BackTab]).await;
    assert_eq!(draw(&mut app, 44, 13), fields);
}

#[tokio::test]
async fn layout_fullscreen_and_resize_preserve_nested_fields_and_manual_hex_scroll() {
    let mut app = packet_app().await;
    keys(&mut app, &[Right, Right, Right]).await;
    let wide = draw(&mut app, 160, 24);
    assert!(
        wide.contains(" rows/0/value ") && wide.contains("0400: fe"),
        "{wide}"
    );
    for (width, height) in [(48, 12), (88, 16), (20, 6), (1, 1), (250, 40)] {
        draw(&mut app, width, height);
    }
    assert_eq!(draw(&mut app, 160, 24), wide);
    input(&mut app, F(3)).await;
    let fields = draw(&mut app, 160, 24);
    assert!(
        fields.contains(" rows/0/value ") && !fields.contains("TEST") && !fields.contains("0400:"),
        "{fields}"
    );
    input(&mut app, Tab).await;
    let hex = draw(&mut app, 160, 24);
    assert!(
        hex.contains("0400: fe") && !hex.contains("TEST") && !hex.contains("321"),
        "{hex}"
    );
    input(&mut app, PageDown).await;
    let scrolled = draw(&mut app, 160, 24);
    assert_ne!(scrolled, hex);
    for (width, height) in [(37, 10), (28, 8), (96, 150), (130, 19)] {
        draw(&mut app, width, height);
    }
    assert_eq!(draw(&mut app, 160, 24), scrolled);
    input(&mut app, Tab).await;
    let log = draw(&mut app, 160, 24);
    assert!(
        log.contains("TEST") && !log.contains("STATS") && !log.contains("321"),
        "{log}"
    );
    input(&mut app, Tab).await;
    assert_eq!(draw(&mut app, 160, 24), fields);
    input(&mut app, Tab).await;
    assert_eq!(draw(&mut app, 160, 24), scrolled);
    input(&mut app, F(3)).await;
    let restored = draw(&mut app, 160, 24);
    assert!(
        restored.contains(" rows/0/value ")
            && restored.contains("STATS")
            && restored.contains("TEST"),
        "{restored}"
    );
    assert!(!app.fullscreen);
}

#[tokio::test]
async fn layout_manual_hex_scroll_survives_the_first_visit_to_details() {
    let mut app = packet_app().await;
    keys(&mut app, &[BackTab, F(3)]).await;
    draw(&mut app, 120, 20);
    input(&mut app, PageDown).await;
    let original = draw(&mut app, 120, 20);
    for _ in 0..3 {
        input(&mut app, Tab).await;
        draw(&mut app, 120, 20);
    }
    let restored = draw(&mut app, 120, 20);
    // The title now identifies the first JSON field. The bytes should not move.
    assert_eq!(restored.lines().nth(1), original.lines().nth(1));
}

#[tokio::test]
async fn layout_objects_expand_both_tabs_and_leave_text_inputs_and_dialogs_alone() {
    let mut app = packet_app().await;
    input(&mut app, Char('o')).await;
    let viewer = draw(&mut app, 140, 28);
    assert!(
        viewer.contains("Object Viewer") && viewer.contains("TEST"),
        "{viewer}"
    );
    input(&mut app, F(3)).await;
    let full = draw(&mut app, 140, 28);
    assert!(
        full.contains("Object Viewer") && !full.contains("TEST") && full.contains("F3  Restore"),
        "{full}"
    );
    input(&mut app, Tab).await;
    assert!(matches!(app.objects.group(), Group::Observer) && app.objects.fullscreen);
    let observer = draw(&mut app, 140, 28);
    assert!(
        observer.contains("Pin an object") && !observer.contains("TEST"),
        "{observer}"
    );
    input(&mut app, F(3)).await;
    assert!(!app.objects.fullscreen);
    assert!(draw(&mut app, 140, 28).contains("TEST"));
    keys(&mut app, &[BackTab, Char('/'), Char('a'), F(3)]).await;
    assert!(app.objects.searching() && !app.objects.fullscreen);
    assert!(draw(&mut app, 140, 28).contains("/a_"));
    input(&mut app, Tab).await;
    assert!(matches!(app.objects.group(), Group::Viewer));
    keys(&mut app, &[Esc, F(1), F(3), Tab]).await;
    assert!(matches!(app.help.as_ref().unwrap().group(), Group::Json));
    keys(&mut app, &[Esc, F(2), F(3), Tab]).await;
    assert!(draw(&mut app, 140, 28).contains("[❯Restore defaults ]"));
    keys(&mut app, &[Esc, Char('t'), F(3), Tab]).await;
    assert!(app.time.open && !app.fullscreen);
    assert_eq!(app.focus, Panel::Log);
    input(&mut app, Esc).await;
    app.emit_down(ChoicesEvent(ChoiceItems(Arc::new(vec!["Realm".into()]))))
        .await
        .unwrap();
    flush(&mut app).await;
    keys(&mut app, &[F(3), Tab]).await;
    assert!(app.modal.opened() && !app.fullscreen);
    assert_eq!(app.focus, Panel::Log);
}

#[tokio::test]
async fn layout_settings_preview_cancel_save_and_hide_hex_while_focused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tui.toml");
    let mut app = packet_app().await;
    app.settings = SettingsFile::read(path.clone());
    keys(&mut app, &[BackTab, F(3)]).await;
    draw(&mut app, 160, 26);
    input(&mut app, PageDown).await;
    let original = buffer(&mut app, 160, 26);
    let edit = [
        Char(' '),
        Down,
        Char(' '),
        Down,
        Char(' '),
        Down,
        Char(' '),
        Down,
        Char(' '),
    ];
    keys(&mut app, &[F(2), Left]).await;
    let screen = draw(&mut app, 160, 26);
    for label in [
        "[Layout]",
        "Adaptive layout",
        "Show HEX",
        "Show statistics",
        "Log column width",
        "40%",
        "STATS",
    ] {
        assert!(screen.contains(label), "{label}\n{screen}");
    }
    keys(&mut app, &edit).await;
    let preview = draw(&mut app, 160, 26);
    assert!(
        preview.contains("45%") && !preview.contains("STATS"),
        "{preview}"
    );
    assert!(!path.exists());
    assert_eq!(app.settings.saved, Settings::default());
    input(&mut app, Esc).await;
    assert_eq!(buffer(&mut app, 160, 26), original);

    keys(&mut app, &[F(2), Left]).await;
    keys(&mut app, &edit).await;
    input(&mut app, Enter).await;
    app.poll_settings(true).await;
    assert!(app.fullscreen && app.focus == Panel::Details);
    let layout = SettingsFile::read(path.clone()).saved.layout;
    assert!(!layout.show_hex && !layout.show_stats && !layout.adaptive);
    assert_eq!(layout.log_width_percent, 45);
    keys(&mut app, &[Tab, F(3)]).await;
    assert_eq!(app.focus, Panel::Log);
    let split = draw(&mut app, 60, 16);
    assert!(
        split.contains("TEST")
            && split.contains("321")
            && !split.contains("HEX")
            && !split.contains("STATS"),
        "{split}"
    );
    input(&mut app, BackTab).await;
    assert_eq!(app.focus, Panel::Details);
    keys(&mut app, &[F(1), Tab]).await;
    assert!(matches!(app.help.as_ref().unwrap().group(), Group::Viewer));
    keys(&mut app, &[Esc, F(2), Left, Tab, Enter]).await;
    assert_eq!(
        app.dialog.as_ref().unwrap().draft.layout,
        Default::default()
    );
    assert_eq!(SettingsFile::read(path.clone()).saved.layout, layout);
    keys(&mut app, &[Tab, Enter]).await;
    app.poll_settings(true).await;
    assert_eq!(SettingsFile::read(path).saved.layout, Default::default());
}

#[tokio::test]
async fn layout_resize_keeps_the_log_window_and_filter_on_the_same_packet() {
    let mut app = app().await;
    for n in 0..40 {
        add(
            &mut app,
            game::PLUGIN_LABEL,
            &format!("P{n:02}"),
            json!({ (id_field()): 42, "index": n }),
        )
        .await;
    }
    keys(&mut app, &[Home, Right, Char('f'), Home]).await;
    assert_eq!(
        app.log_viewer.filter_target(),
        Some((game::PLUGIN_LABEL, 42))
    );
    for _ in 0..14 {
        input(&mut app, Down).await;
    }
    let original = draw(&mut app, 160, 28);
    assert!(
        original.contains("P00") && original.contains("P14"),
        "{original}"
    );
    for (width, height) in [(55, 10), (80, 14), (190, 50), (22, 6)] {
        draw(&mut app, width, height);
    }
    assert_eq!(app.log_viewer.selected(), Some(14));
    assert_eq!(
        app.log_viewer.filter_target(),
        Some((game::PLUGIN_LABEL, 42))
    );
    assert_eq!(draw(&mut app, 160, 28), original);
}
