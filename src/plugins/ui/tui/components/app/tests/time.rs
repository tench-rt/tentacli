use super::*;
use crate::plugins::ui::tui::components::log_viewer::TimeRange;
use chrono::{Local, TimeZone};

fn noon() -> i64 {
    Local
        .with_ymd_and_hms(2026, 1, 1, 12, 0, 0)
        .unwrap()
        .timestamp_millis()
}

async fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        input(app, KeyCode::Char(ch)).await;
    }
}

#[tokio::test]
async fn time_dialog_jumps_and_shows_the_selected_packet_without_changing_the_filter() {
    let mut app = app().await;
    for (row, offset) in test_rows(4).into_iter().zip([10, 124, 124, 999]) {
        app.append(game::PLUGIN_LABEL, noon() + offset, vec![row])
            .await
            .unwrap();
    }
    type_text(&mut app, "t12:00:00.123").await;
    let screen = draw(&mut app, 120, 27);
    assert!(
        screen.contains("Time navigation") && screen.contains("Enter  Jump"),
        "{screen}"
    );
    input(&mut app, KeyCode::F(1)).await;
    for height in [16, 27, 38] {
        let help = draw(&mut app, 120, height);
        let (preview, commands) = help.split_once("Keyboard shortcuts").unwrap();
        assert!(
            preview.contains("12:00:00.123") && preview.contains("optional"),
            "{help}"
        );
        assert!(commands.contains("› Time navigation"), "{help}");
    }
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(draw(&mut app, 120, 27), screen);
    input(&mut app, KeyCode::Enter).await;
    assert!(!app.time.open && app.log_viewer.history.query.range.is_none());
    assert_eq!(app.log_viewer.selected(), Some(1));
    assert!(draw(&mut app, 155, 27).contains("\"index\": 1"));
    type_text(&mut app, "T12:31").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(app.time.open && draw(&mut app, 120, 27).contains("No visible entry"));
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.selected(), Some(1));
}

#[tokio::test]
async fn time_dialog_range_is_inclusive_and_escape_keeps_the_selected_packet() {
    let mut app = app().await;
    for (row, offset) in test_rows(5).into_iter().zip([0, 700, 1_000, 1_999, 2_000]) {
        app.append(game::PLUGIN_LABEL, noon() + offset, vec![row])
            .await
            .unwrap();
    }
    type_text(&mut app, "t12:00:00.700").await;
    input(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "12:00:01").await;
    assert!(draw(&mut app, 100, 25).contains("Enter  Apply"));
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(app.log_viewer.selected(), Some(1));
    assert_eq!(app.log_viewer.history.count(0), 3);
    let screen = draw(&mut app, 144, 30);
    assert!(
        screen.contains("12:00:00.700 – 12:00:01.999") && screen.contains("Clear time"),
        "{screen}"
    );
    input(&mut app, KeyCode::Down).await;
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.selected(), Some(2));
    assert_eq!(app.log_viewer.history.count(0), 5);
}

#[tokio::test]
async fn time_dialog_rejects_bad_input_without_consuming_app_commands_or_selection() {
    let mut app = app().await;
    app.append(game::PLUGIN_LABEL, noon(), test_rows(2))
        .await
        .unwrap();
    type_text(&mut app, "tqofa25:63").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(draw(&mut app, 100, 25).contains("Use HH:MM"));
    assert!(!app.shutdown.is_cancelled() && !app.objects.holds_focus());
    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
        .await
        .unwrap();
    type_text(&mut app, "12:32").await;
    input(&mut app, KeyCode::Down).await;
    type_text(&mut app, "12:15").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(draw(&mut app, 100, 25).contains("End must be"));
    for (w, h) in [(12, 4), (32, 8), (55, 14), (80, 20)] {
        draw(&mut app, w, h);
    }
    input(&mut app, KeyCode::Esc).await;
    assert!(!app.time.open && app.log_viewer.history.query.range.is_none());
    assert_eq!(app.log_viewer.selected(), Some(1));
}

#[tokio::test]
async fn time_navigation_handles_midnight_dates_and_minute_precision() {
    let mut app = app().await;
    let midnight = Local
        .with_ymd_and_hms(2026, 1, 2, 0, 0, 0)
        .unwrap()
        .timestamp_millis();
    for (row, offset) in test_rows(5)
        .into_iter()
        .zip([-1_500, -25, 3, 59_999, 60_000])
    {
        app.append(game::PLUGIN_LABEL, midnight + offset, vec![row])
            .await
            .unwrap();
    }
    type_text(&mut app, "t00:00").await;
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(app.log_viewer.selected(), Some(2));
    type_text(&mut app, "t23:59").await;
    input(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "00:00").await;
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(
        app.log_viewer.history.query.range,
        Some(TimeRange {
            start: midnight - 60_000,
            end: midnight + 59_999
        })
    );
    assert_eq!(app.log_viewer.history.count(0), 4);
    type_text(&mut app, "t2026-01-02 00:00:00.004").await;
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(app.log_viewer.selected(), Some(3));
    type_text(&mut app, "t2026-02-30 00:00:00").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(app.time.open && draw(&mut app, 120, 22).contains("Use YYYY-MM-DD"));
}

#[tokio::test]
async fn time_range_empty_view_recovers_and_accepts_new_packets_in_the_interval_only() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    app.append(label, noon(), test_rows(1)).await.unwrap();
    type_text(&mut app, "t12:00:03").await;
    input(&mut app, KeyCode::Tab).await;
    type_text(&mut app, "12:00:03.4").await;
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(app.log_viewer.selected(), None);
    assert!(app.selected_label.is_none());
    assert!(draw(&mut app, 135, 23).contains("No matching packets"));
    app.append(label, noon() + 3_499, test_rows(1))
        .await
        .unwrap();
    app.append(label, noon() + 3_500, test_rows(1))
        .await
        .unwrap();
    assert_eq!(app.log_viewer.history.count(0), 1);
    assert_eq!(app.log_viewer.selected(), Some(1));
    assert_eq!(app.selected_label, Some(label));
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.history.count(0), 3);
    assert_eq!(app.log_viewer.selected(), Some(1));
}

#[tokio::test]
async fn time_navigation_tracks_retained_bounds_and_skips_status_messages_on_jump() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    app.log_viewer.history.settings.mode = crate::plugins::utils::recording::Mode::Memory;
    app.log_viewer.history.settings.memory_mib = 1;
    input(&mut app, KeyCode::Char('t')).await;
    assert!(draw(&mut app, 120, 27).contains("Waiting for packets"));
    app.ingest(
        label,
        noon(),
        vec![OutputItem::Message(Message {
            msg_type: MsgType::Info,
            text: "Ready".into(),
        })],
    )
    .await;
    assert!(draw(&mut app, 120, 27).contains("12:00:00.000"));
    app.ingest(label, noon() + 1, test_rows(1)).await;
    assert!(draw(&mut app, 120, 27).contains("12:00:00.001"));
    type_text(&mut app, "12:00").await;
    input(&mut app, KeyCode::Enter).await;
    assert_eq!(app.log_viewer.selected(), Some(1));
    app.ingest(label, noon() + 2, test_rows(100)).await;
    assert!(app.log_viewer.history.discarded() > 2);
    assert_eq!(
        app.log_viewer.history.times(),
        Some(TimeRange {
            start: noon() + 2,
            end: noon() + 2,
        })
    );
    assert_eq!(
        app.log_viewer.jump(noon()),
        Ok(Some(app.log_viewer.history.discarded()))
    );
}

#[tokio::test]
async fn time_jump_stops_at_first_matching_packet_and_freezes_the_live_tail() {
    let mut app = app().await;
    for (row, timestamp) in test_rows(5).into_iter().zip([10, 30, 30, 20, 50]) {
        app.append(game::PLUGIN_LABEL, timestamp, vec![row])
            .await
            .unwrap();
    }
    let log = &mut app.log_viewer;
    assert_eq!(log.jump(30), Ok(Some(1)));
    assert_eq!(log.jump(11), Ok(Some(1)));
    assert_eq!(log.jump(0), Ok(Some(0)));
    assert_eq!(log.jump(31), Ok(Some(4)));
    assert!(log.jump(51).is_err());
    assert_eq!(log.selected(), Some(4));
    log.jump(30).unwrap();
    app.append(game::PLUGIN_LABEL, 60, test_rows(1))
        .await
        .unwrap();
    assert_eq!(app.log_viewer.selected(), Some(1));
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(5));
}

#[tokio::test]
async fn time_jump_waits_for_an_older_id_filter_and_can_be_cancelled() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = game::PLUGIN_LABEL;
    for (i, row) in test_rows(160).into_iter().enumerate() {
        app.ingest(label, noon() + i as i64, vec![row]).await;
    }
    app.log_viewer.filter(Some((label, 42)));
    type_text(&mut app, "t12:00:00.001").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(app.time.waiting);
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.selected(), Some(70));
    assert!(!app.time.open && !app.time.waiting);
    assert!(draw(&mut app, 170, 24).contains("\"index\": 70"));

    app.log_viewer.filter(Some((label, 42)));
    type_text(&mut app, "t12:00").await;
    input(&mut app, KeyCode::Enter).await;
    assert!(app.time.waiting);
    input(&mut app, KeyCode::Esc).await;
    finish_search(&mut app).await;
    assert!(!app.time.open && !app.time.waiting);
    assert_eq!(app.log_viewer.selected(), Some(70));
}

#[tokio::test]
async fn time_range_filters_cold_pages_live_rows_and_object_ids_together() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = game::PLUGIN_LABEL;
    for (i, row) in test_rows(160).into_iter().enumerate() {
        app.ingest(label, i as i64, vec![row]).await;
    }
    let log = &mut app.log_viewer;
    assert_eq!(log.jump(11), Ok(Some(11)));
    let range = TimeRange { start: 3, end: 70 };
    log.set_range(Some(range));
    finish_search(&mut app).await;
    let log = &mut app.log_viewer;
    assert_eq!(log.history.count(0), 68);
    assert_eq!(log.selected(), Some(3));
    assert_eq!(log.jump(2), Ok(Some(3)));
    assert_eq!(log.jump(70), Ok(Some(70)));
    assert!(log.jump(71).is_err());
    log.filter(Some((label, 42)));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 1);
    let narrow = draw(&mut app, 80, 20);
    assert!(
        narrow.contains(" TIME ") && narrow.contains("0x0000002A"),
        "{narrow}"
    );
    assert_eq!(app.log_viewer.jump(0), Ok(Some(70)));
    app.append(label, 71, test_rows(1)).await.unwrap();
    assert_eq!(app.log_viewer.history.count(0), 1);
    app.append(label, 69, test_rows(1)).await.unwrap();
    assert_eq!(app.log_viewer.history.count(0), 2);
    app.log_viewer.set_range(None);
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 4);
    assert_eq!(app.log_viewer.selected(), Some(70));
    assert_eq!(app.log_viewer.filter_target(), Some((label, 42)));
}
