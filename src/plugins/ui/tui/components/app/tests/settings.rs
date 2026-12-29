use super::*;
use crate::plugins::ui::tui::settings::Theme;
use std::fs;

const SPACE: KeyCode = KeyCode::Char(' ');

#[tokio::test]
async fn settings_tabs_stay_directly_under_the_title() {
    let mut app = app().await;
    input(&mut app, KeyCode::F(2)).await;
    for height in [14, 18, 30] {
        for label in ["General", "HEX", "Object Observer", "Layout"] {
            let screen = draw(&mut app, 120, height);
            let mut rows = screen
                .lines()
                .skip_while(|line| !line.contains(" Settings "));
            rows.next().unwrap();
            assert!(
                rows.next().unwrap().contains(&format!("[{label}]")),
                "{screen}"
            );
            input(&mut app, KeyCode::Right).await;
        }
    }
}

#[tokio::test]
async fn settings_preview_is_reversible_even_after_scrolling_and_resizing() {
    use KeyCode::*;
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("LONG".into());
    packet.set_body(vec![0xaa; 1024]);
    packet.set_json(json!({"text": "wrap ".repeat(600), "tail": 170}).to_string());
    packet.metadata.offsets_info.insert(
        "tail".into(),
        MetadataValue {
            offset: 1023,
            size: 1,
        },
    );
    add_packet(&mut app, game::PLUGIN_LABEL, packet).await;
    keys(&mut app, &[Right, End]).await;
    let original = buffer(&mut app, 160, 25);
    let text = draw(&mut app, 160, 25);
    assert!(text.contains("F2  Settings") && text.contains("03f0:") && text.contains(" tail "));
    keys(&mut app, &[F(2), SPACE, Down]).await;
    assert_eq!(
        app.dialog.as_ref().unwrap().draft.general.theme,
        Theme::HighContrast
    );
    let contrast = buffer(&mut app, 160, 25);
    assert!(
        contrast
            .content
            .iter()
            .any(|cell| cell.bg == Color::LightCyan)
    );
    input(&mut app, Down).await;
    let mono = buffer(&mut app, 160, 25);
    assert!(mono.content.iter().all(|cell| {
        matches!(cell.fg, Color::White | Color::Black)
            && matches!(cell.bg, Color::White | Color::Black)
    }));
    assert_eq!(app.settings.saved.general.theme, Theme::Default);
    input(&mut app, Esc).await;
    assert_eq!(app.dialog.as_ref().unwrap().draft, Settings::default());
    keys(&mut app, &[Down, SPACE, Right, SPACE]).await;
    let preview = draw(&mut app, 160, 25);
    assert!(
        preview.contains("[HEX]") && preview.contains("Highlight markers"),
        "{preview}"
    );
    assert!(
        preview.contains("E Event") && preview.contains("❯ tail"),
        "{preview}"
    );
    for (width, height) in [(12, 4), (32, 9), (50, 13), (200, 46)] {
        draw(&mut app, width, height);
    }
    keys(
        &mut app,
        &[Right, Down, SPACE, Char('q'), Char('o'), F(1), Esc],
    )
    .await;
    assert!(app.dialog.is_none() && app.help.is_none() && !app.shutdown.is_cancelled());
    assert_eq!(buffer(&mut app, 160, 25), original);
}

#[tokio::test]
async fn settings_reset_is_local_and_save_persists_all_tabs() {
    use KeyCode::*;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile").join("tui.toml");
    let mut app = app().await;
    app.settings = SettingsFile::read(path.clone());
    keys(
        &mut app,
        &[F(2), SPACE, Down, SPACE, Down, SPACE, Right, SPACE, Right],
    )
    .await;
    let observer = draw(&mut app, 120, 26);
    for text in [
        "[Object Observer]",
        "❯ Highlight duration",
        "3000 ms",
        "Highlight animation",
        "Change markers",
        "Restore defaults",
        "[ Save ]",
    ] {
        assert!(observer.contains(text), "{text}\n{observer}");
    }
    keys(
        &mut app,
        &[SPACE, Down, SPACE, Down, SPACE, Down, SPACE, Tab, SPACE],
    )
    .await;
    let draft = app.dialog.as_ref().unwrap().draft;
    assert_eq!(draft.object_observer, Default::default());
    assert_eq!(draft.general.theme, Theme::HighContrast);
    assert!(draft.general.additional_markers && draft.hex.highlight_markers);
    app.key(KeyEvent::new(Tab, KeyModifiers::SHIFT))
        .await
        .unwrap();
    keys(
        &mut app,
        &[Down, SPACE, Up, SPACE, Down, SPACE, Down, SPACE],
    )
    .await;
    let draft = app.dialog.as_ref().unwrap().draft;
    assert_eq!(draft.object_observer.highlight_duration_ms, 2000);
    assert!(!draft.object_observer.highlight_animation && draft.object_observer.change_markers);
    assert!(!path.exists());
    keys(&mut app, &[BackTab, SPACE]).await;
    app.poll_settings(true).await;
    assert!(app.dialog.is_none());
    assert_eq!(app.settings.saved, draft);
    let reloaded = SettingsFile::read(path.clone());
    assert!(reloaded.warning.is_none());
    assert_eq!(reloaded.saved, draft);
    let contents = fs::read_to_string(&path).unwrap();
    assert!(contents.contains("highlight_duration_ms = 2000"));
    keys(&mut app, &[F(2), Tab, SPACE, Esc]).await;
    assert_eq!(fs::read_to_string(path).unwrap(), contents);
    assert_eq!(app.settings.saved, draft);
}

#[tokio::test]
async fn settings_enter_saves_the_preview_from_options_and_open_choices() {
    use KeyCode::*;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tui.toml");
    let mut app = app().await;
    app.settings = SettingsFile::read(path.clone());

    keys(&mut app, &[F(2), Down, SPACE, Right, SPACE]).await;
    assert!(!path.exists());
    input(&mut app, Enter).await;
    app.poll_settings(true).await;
    assert!(app.dialog.is_none());
    let saved = SettingsFile::read(path.clone()).saved;
    assert!(saved.general.additional_markers && saved.hex.highlight_markers);

    keys(&mut app, &[F(2), SPACE, Down, Enter]).await;
    app.poll_settings(true).await;
    assert!(app.dialog.is_none());
    assert_eq!(
        SettingsFile::read(path).saved.general.theme,
        Theme::HighContrast
    );
}

#[tokio::test]
async fn settings_enter_and_space_activate_the_focused_button() {
    use KeyCode::*;
    for activate in [Enter, SPACE] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tui.toml");
        let mut app = app().await;
        app.settings = SettingsFile::read(path.clone());

        keys(&mut app, &[F(2), Down, SPACE, Right, SPACE, Tab]).await;
        assert!(app.dialog.as_ref().unwrap().draft.hex.highlight_markers);
        input(&mut app, activate).await;
        app.poll_settings(true).await;
        let draft = app
            .dialog
            .as_ref()
            .expect("Restore keeps Settings open")
            .draft;
        assert!(draft.general.additional_markers && !draft.hex.highlight_markers);
        assert_eq!(app.settings.saved, Settings::default());
        assert!(!path.exists());
        let reset = draw(&mut app, 90, 22);
        assert!(
            reset.contains("[HEX]") && reset.contains("[❯Restore defaults ]"),
            "{reset}"
        );
        assert!(reset.contains("Space/Enter  Reset"), "{reset}");
        assert!(draw(&mut app, 26, 10).contains("Space/Enter Reset"));

        input(&mut app, Tab).await;
        let save = draw(&mut app, 90, 22);
        assert!(
            save.contains("[❯Save ]") && save.contains("Space/Enter  Save"),
            "{save}"
        );
        assert!(draw(&mut app, 26, 10).contains("Space/Enter Save"));
        input(&mut app, activate).await;
        app.poll_settings(true).await;
        assert!(app.dialog.is_none());
        assert_eq!(app.settings.saved, draft);
        assert_eq!(SettingsFile::read(path).saved, draft);
    }
}

#[tokio::test]
async fn settings_invalid_profile_warns_without_blocking_startup_or_clobbering_the_file() {
    use KeyCode::*;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tui.toml");
    let typo = "[general]\ntheme = 'night'\n";
    fs::write(&path, typo).unwrap();
    let mut app = app().await;
    app.settings = SettingsFile::read(path.clone());
    add(&mut app, "no-source", "TRAFFIC", json!({"value": 7})).await;
    let screen = draw(&mut app, 120, 26);
    assert!(
        screen.contains("TRAFFIC") && screen.contains("Invalid tui.toml at line 2"),
        "{screen}"
    );
    input(&mut app, F(2)).await;
    let narrow = draw(&mut app, 38, 19);
    assert!(
        narrow.lines().last().unwrap().ends_with("tui.toml"),
        "{narrow}"
    );
    input(&mut app, Esc).await;
    assert_eq!(fs::read_to_string(&path).unwrap(), typo);
    keys(&mut app, &[F(2), BackTab, Enter]).await;
    app.poll_settings(true).await;
    assert!(SettingsFile::read(path).warning.is_none());
    assert!(app.settings.warning.is_none());
}

#[tokio::test]
async fn settings_failed_save_preserves_the_draft_for_retry() {
    use KeyCode::*;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    fs::write(&profile, "file in the way").unwrap();
    let path = profile.join("tui.toml");
    let mut app = app().await;
    app.settings = SettingsFile::read(path.clone());
    keys(&mut app, &[F(2), Down, SPACE, Enter]).await;
    app.poll_settings(true).await;
    assert!(draw(&mut app, 90, 22).contains("Save failed"));
    assert!(draw(&mut app, 24, 7).contains("Save failed"));
    assert!(
        app.dialog
            .as_ref()
            .unwrap()
            .draft
            .general
            .additional_markers
    );
    assert!(!app.settings.saved.general.additional_markers);
    assert_eq!(fs::read_to_string(&profile).unwrap(), "file in the way");
    fs::remove_file(profile).unwrap();
    input(&mut app, Enter).await;
    app.poll_settings(true).await;
    assert!(app.dialog.is_none() && app.settings.warning.is_none());
    assert!(SettingsFile::read(path).saved.general.additional_markers);
}

#[tokio::test]
async fn settings_keep_search_focus_and_do_not_accept_server_choices() {
    use KeyCode::*;
    let mut app = app().await;
    keys(&mut app, &[Char('o'), Char('/'), Char('a')]).await;
    let search = buffer(&mut app, 120, 24);
    keys(&mut app, &[F(2), Right, Right, Down, SPACE]).await;
    let preview = draw(&mut app, 120, 24);
    assert!(preview.contains("[Object Observer]") && preview.contains("Highlight animation"));
    input(&mut app, Esc).await;
    assert_eq!(buffer(&mut app, 120, 24), search);
    keys(&mut app, &[Char('b'), F(2)]).await;
    app.emit_down(ChoicesEvent(ChoiceItems(Arc::new(vec!["Realm".into()]))))
        .await
        .unwrap();
    flush(&mut app).await;
    keys(&mut app, &[SPACE, Esc, Esc]).await;
    assert!(app.modal.opened() && app.dialog.is_none());
    assert!(app.objects.searching());

    let dir = tempfile::tempdir().unwrap();
    app.settings = SettingsFile::read(dir.path().join("tui.toml"));
    keys(&mut app, &[F(2), Enter]).await;
    app.poll_settings(true).await;
    assert!(app.modal.opened() && app.dialog.is_none());
    assert!(app.objects.searching());
}

#[tokio::test]
async fn settings_hold_the_current_packet_while_traffic_and_recording_continue() {
    use crate::plugins::utils::recording::{Capture, Recorder, Settings as Recording};
    use crate::plugins::utils::session::ten::Reader;
    use KeyCode::*;
    let dir = tempfile::tempdir().unwrap();
    let (recorder, worker) = Recorder::start(
        Recording {
            directory: dir.path().to_owned(),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let context = SharedContext::default();
    context.write().await.insert(recorder.clone());
    let mut app = app_with_context(context.clone()).await;
    app.save.recorder = Some(recorder.clone());
    // The test network starts recording when it receives WORLD.
    let label = "session-test";
    let mut capture = Capture::new(&*context.read().await, label).unwrap();
    add(&mut app, label, "FIRST", json!({"value": 1})).await;
    input(&mut app, F(2)).await;
    let mut target = "";
    for name in ["WORLD", "NEXT"] {
        let mut packet = Packet::default();
        packet.set_opcode(PacketOpcode::U16(77));
        packet.set_packet_name(name.into());
        packet.set_body(vec![1, 2, 3]);
        packet.set_packet_size(7);
        capture.prepare(&packet, &context).await;
        capture.commit(&packet);
        let outputs = Arc::new(vec![HandlerOutput::Packets(vec![packet])]);
        assert!(
            !app.receive(OrderedOutput::new(label, outputs), &mut target)
                .await
                .unwrap()
        );
    }
    assert_eq!(app.log_viewer.history.retained(), 3);
    assert!(app.dialog.is_some());
    let path = dir.path().join("settings.ten");
    recorder.save(path.clone()).await.unwrap();
    recorder.finish(worker).await.unwrap();
    assert_eq!(recorder.summary().packets, 2);
    assert!(Reader::open(fs::File::open(path).unwrap()).is_ok());
    input(&mut app, Esc).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    // Closing the dialog resumes the existing follow mode on the next arrival.
    add(&mut app, label, "AFTER", json!({"value": 4})).await;
    assert_eq!(app.log_viewer.selected(), Some(3));
}

#[tokio::test]
async fn settings_layout_handles_narrow_and_resized_terminals() {
    use KeyCode::*;
    let mut app = app().await;
    keys(&mut app, &[F(2), Right, Right]).await;
    for (width, height) in [
        (1, 1),
        (6, 3),
        (15, 5),
        (21, 7),
        (26, 10),
        (40, 13),
        (66, 19),
        (120, 35),
    ] {
        let text = draw(&mut app, width, height);
        if width >= 21 {
            assert!(text.contains("Object Observer"), "{text}");
        }
        if width == 21 {
            assert!(
                text.contains("❯ Duration [3000ms]") && text.contains("[ Reset ] [ Save ]"),
                "{text}"
            );
        }
        if width == 26 {
            assert!(
                text.contains("Time to keep changes")
                    && text.contains("Space Edit  Enter Save")
                    && !text.contains("‹X"),
                "{text}"
            );
        }
        if width >= 66 {
            for hint in [
                "┏",
                "❯ Highlight duration",
                "Space  Edit",
                "Enter  Save",
                "Tab  Focus",
                "Esc  Cancel",
            ] {
                assert!(text.contains(hint), "{hint}\n{text}");
            }
        }
        input(&mut app, SPACE).await;
        let picker = draw(&mut app, width, height);
        if width >= 40 {
            assert!(
                picker.contains("Space  Apply") && picker.contains("Enter  Save"),
                "{picker}"
            );
        }
        input(&mut app, Esc).await;
        assert!(app.dialog.is_some());
    }
    keys(&mut app, &[Right, Right]).await;
    let general = draw(&mut app, 66, 19);
    assert!(
        general.contains("[General]") && general.contains("Additional markers"),
        "{general}"
    );
    let mut empty = App::new("TENTACLI");
    keys(&mut empty, &[F(2), Right]).await;
    let hex = draw(&mut empty, 70, 18);
    assert!(hex.contains("[HEX]") && !hex.contains("Object Observer"));
}
