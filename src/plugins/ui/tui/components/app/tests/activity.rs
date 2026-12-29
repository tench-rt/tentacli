use super::*;
use crate::plugins::games::openarena::PLUGIN_LABEL as OA;
use crate::plugins::ui::tui::theme::{EXCLUDED_FG, MATCH_BG};

fn snapshot() -> Packet {
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_SNAPSHOT".into());
    packet.set_json(json!({
        "sequence": 101,
        "snapshot": {"entities": [
            {"entity_id": 0, "event": "ITEM_PICKUP", "name": "Angel", "item_name": "Lightning Gun"},
            {"entity_id": 1, "event": "FIRE_WEAPON", "name": "Dark", "weapon": "SHOTGUN"},
        ]}
    }).to_string());
    packet.set_body(vec![0xab, 0xcd, 0xef, 0x12]);
    for (offset, field) in ["0/entity_id", "0/event", "1/entity_id", "1/event"]
        .iter()
        .enumerate()
    {
        packet.metadata.offsets_info.insert(
            format!("snapshot/entities/{field}"),
            MetadataValue { offset, size: 1 },
        );
    }
    packet
}

#[tokio::test]
async fn help_shows_activity_controls_only_when_available() {
    let mut app = app().await;
    add(&mut app, "no-source", "TEST_PACKET", json!({})).await;
    input(&mut app, KeyCode::F(1)).await;
    let plain = draw(&mut app, 68, 20);
    assert!(!plain.contains("Activity") && !plain.contains("Scroll HEX"));
    input(&mut app, KeyCode::Esc).await;

    add_packet(&mut app, OA, snapshot()).await;
    input(&mut app, KeyCode::F(1)).await;
    assert!(draw(&mut app, 68, 20).contains("Switch to Activity"));
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::F(1)).await;
    let events = draw(&mut app, 68, 20);
    assert!(
        events.contains("Switch to packets") && events.contains("Scroll HEX"),
        "{events}"
    );
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::Esc).await;
    assert!(app.log_viewer.in_activity());
}

#[tokio::test]
async fn activity_tracks_two_events_in_one_packet_and_independent_selections() {
    let mut app = app().await;
    add_packet(&mut app, OA, snapshot()).await;
    add(
        &mut app,
        OA,
        "SVC_SNAPSHOT",
        json!({"sequence":102, "snapshot":{"entities":[]}}),
    )
    .await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("PACKETS") && screen.contains("Activity"));
    assert!(screen.contains("\"sequence\": 102"));
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 200, 30);
    assert!(
        screen.contains("ACTIVITY") && screen.contains("2 events"),
        "{screen}"
    );
    assert!(screen.contains("Angel · Lightning Gun"));
    assert!(screen.contains("Dark · SHOTGUN"));
    assert!(screen.contains("SVC_SNAPSHOT · snapshot/entities/1/event"));
    assert!(highlighted(&mut app, MATCH_BG).contains("12"));
    input(&mut app, KeyCode::Up).await;
    let highlighted = highlighted(&mut app, MATCH_BG);
    assert!(
        highlighted.contains("ITEM_PICKUP") && highlighted.contains("cd"),
        "{highlighted}"
    );
    assert!(!highlighted.contains("FIRE_WEAPON"));
    input(&mut app, KeyCode::Char('A')).await;
    assert!(draw(&mut app, 200, 25).contains("\"sequence\": 102"));
    input(&mut app, KeyCode::Home).await;
    input(&mut app, KeyCode::Char('a')).await;
    add_packet(&mut app, OA, snapshot()).await;
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/0/event")
    );
    assert_eq!(app.log_viewer.history.retained(), 3);
    input(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.json_navigator.activity_path(), None);
    assert!(draw(&mut app, 200, 25).contains("\"sequence\": 101"));
}

#[tokio::test]
async fn activity_centers_the_whole_dump_on_the_event_and_pages_without_changing_it() {
    let mut app = app().await;
    let mut packet = snapshot();
    let path = "snapshot/entities/1/event";
    let mut body = vec![0x5c; 1024];
    body[..3].copy_from_slice(&[0xab, 0xcd, 0xef]);
    // An 11-bit field straddling two HEX rows.
    body[0x1af..=0x1b0].copy_from_slice(&[0x8b, 0xff]);
    packet.set_body(body);
    packet.metadata.offsets_info.insert(
        path.into(),
        MetadataValue {
            offset: 0x1af,
            size: 2,
        },
    );
    packet
        .metadata
        .bit_ranges
        .insert(path.into(), 0x1af * 8 + 5..0x1b1 * 8);
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let center = draw(&mut app, 200, 21);
    assert!(center.contains("event · 01af–01b0") && center.contains("PgUp/Dn"));
    assert!(center.contains("01a0: 5c") && center.contains("01b0: ff 5c"));
    assert!(center.contains("11 bits  8B 10001011 FF 11111111"));
    let bytes = highlighted(&mut app, MATCH_BG);
    // Bits 5..7 cover only part of the high digit of 8B. All of FF follows.
    assert!(bytes.contains("8ff") && !bytes.contains("8b") && !bytes.contains("5c"));

    input(&mut app, KeyCode::PageUp).await;
    add_packet(&mut app, OA, snapshot()).await;
    input(&mut app, KeyCode::PageUp).await;
    let start = draw(&mut app, 200, 21);
    assert!(start.contains("0000: ab cd ef 5c") && start.contains("01af–01b0"));
    for _ in 0..4 {
        input(&mut app, KeyCode::PageDown).await;
        draw(&mut app, 200, 21);
    }
    let end = draw(&mut app, 200, 21);
    assert!(end.contains("03f0: 5c") && !end.contains("01a0:"));
    input(&mut app, KeyCode::Right).await;
    let inspect = draw(&mut app, 200, 21);
    assert!(inspect.contains(path) && inspect.contains("01b0: ff 5c"));
    input(&mut app, KeyCode::Esc).await;
    assert!(draw(&mut app, 200, 21).contains("01a0: 5c"));
    input(&mut app, KeyCode::Up).await;
    let first = draw(&mut app, 200, 21);
    assert!(first.contains("event · 0001") && first.contains("0000: ab cd ef 5c"));
    assert!(!first.contains("11 bits"));
}

#[tokio::test]
async fn activity_with_no_wire_range_shows_the_packet_without_claiming_unrelated_bytes() {
    let mut app = app().await;
    let mut packet = snapshot();
    packet
        .metadata
        .offsets_info
        .remove("snapshot/entities/1/event");
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let card = draw(&mut app, 200, 21);
    assert!(!card.contains("DECOMPRESSED"));
    assert!(card.contains("No bytes") && card.contains("0000: ab cd ef 12"));
    assert!(!highlighted(&mut app, MATCH_BG).contains("12"));
}

#[tokio::test]
async fn empty_entities_do_not_select_the_adjacent_marker_in_hex() {
    use crate::plugins::ui::tui::theme::HEX_HIGHLIGHT_BG;

    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_SNAPSHOT".into());
    packet.set_body(vec![0x26, 0x2b]);
    packet.set_json(
        json!({
            "snapshot": {"entities": [], "entities_end": "ENTITYNUM_NONE (1023)"},
            "message_end": "SVC_EOF",
            "padding_bits": 2
        })
        .to_string(),
    );
    packet.metadata.offsets_info.insert(
        "snapshot/entities_end".into(),
        MetadataValue { offset: 0, size: 2 },
    );
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Right).await;
    assert!(draw(&mut app, 200, 21).contains("snapshot/entities "));
    assert!(!highlighted(&mut app, HEX_HIGHLIGHT_BG).contains("26 2b"));
    input(&mut app, KeyCode::Down).await;
    assert!(draw(&mut app, 200, 21).contains("snapshot/entities_end"));
    assert!(highlighted(&mut app, HEX_HIGHLIGHT_BG).contains("26 2b"));
}

#[tokio::test]
async fn up_from_the_first_snapshot_field_reaches_the_packet_header() {
    let mut app = app().await;
    let mut packet = snapshot();
    packet.set_json(json!({
        "sequence": 61,
        "reliable_ack": 1,
        "snapshot": {
            "server_time_ms": 1039399150,
            "entities": [
                {"entity_id": 1, "event": "ITEM_PICKUP", "name": "Dark", "item_name": "Grenade Launcher",
                 "description": "more fields ".repeat(120)}
            ]
        },
        "message_end": "SVC_EOF",
        "padding_bits": 4
    }).to_string());
    packet.metadata.decompressed = true;
    packet.set_body(vec![0x3d, 0, 0, 0, 1, 0, 0, 0, 7, 0x27, 0x02]);
    packet.metadata.offsets_info.clear();
    for (field, offset, size) in [
        ("sequence", 0, 4),
        ("reliable_ack", 4, 4),
        ("snapshot", 8, 3),
        ("snapshot/entities/0/event", 9, 2),
    ] {
        packet
            .metadata
            .offsets_info
            .insert(field.into(), MetadataValue { offset, size });
    }
    packet
        .metadata
        .bit_ranges
        .insert("snapshot/entities/0/event".into(), 72..83);
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert!(draw(&mut app, 200, 21).contains("DECOMPRESSED"));
    input(&mut app, KeyCode::Right).await;
    for path in [
        "snapshot/entities/0/event",
        "snapshot/entities/0/entity_id",
        "snapshot/entities/0",
        "snapshot/entities",
        "snapshot/server_time_ms",
        "snapshot",
        "reliable_ack",
        "sequence",
    ] {
        let screen = draw(&mut app, 200, 21);
        assert!(
            screen
                .lines()
                .any(|line| line.contains(&format!(" {path} "))),
            "{path}"
        );
        input(&mut app, KeyCode::Up).await;
    }
    let header = draw(&mut app, 200, 21);
    assert!(header.lines().nth(2).unwrap().contains('{'));
    assert!(header.contains("\"sequence\": 61") && header.contains("\"reliable_ack\": 1"));
    let selected = highlighted(&mut app, crate::plugins::ui::tui::theme::HEX_HIGHLIGHT_BG);
    assert!(selected.contains("3d 00 00 00"));
    input(&mut app, KeyCode::Down).await;
    let ack = draw(&mut app, 200, 21);
    assert!(ack.contains("DECOMPRESSED") && ack.contains("3d 00 00 00 01 00 00 00"));
    assert!(!ack.contains("LSB first") && !ack.contains("event bits"));
    assert!(
        highlighted(&mut app, crate::plugins::ui::tui::theme::HEX_HIGHLIGHT_BG)
            .contains("01 00 00 00")
    );
    assert!(highlighted(&mut app, MATCH_BG).contains("27 2"));
    input(&mut app, KeyCode::Esc).await;
    assert!(draw(&mut app, 200, 21).contains("Dark · Grenade Launcher"));
}

#[tokio::test]
async fn activity_keeps_the_selected_field_visible_after_wrapped_commands() {
    let mut app = app().await;
    let mut packet = snapshot();
    let original: Value = serde_json::from_str(&packet.content.json).unwrap();
    packet.set_json(
        json!({
            "commands": [{"text": "x".repeat(950)}, {"text": "x".repeat(950)}],
            "snapshot": original["snapshot"],
            "extra": {"flags": 0, "active": false, "items": [], "note": null, "end_marker": "LAST_FIELD"}
        })
        .to_string(),
    );
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let compact = draw(&mut app, 200, 21);
    // Keep the selected entity first even when earlier commands fill several pages.
    assert!(compact.contains("Inspect packet") && compact.contains("Weapon        SHOTGUN"));
    assert!(highlighted(&mut app, MATCH_BG).ends_with("12"));
    for _ in 0..8 {
        app.key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::SHIFT))
            .await
            .unwrap();
        flush(&mut app).await;
        if draw(&mut app, 200, 21).contains("LAST_FIELD") {
            break;
        }
    }
    let last = draw(&mut app, 200, 21);
    assert!(last.contains("LAST_FIELD"), "{last}");
    keys(&mut app, &[KeyCode::Tab, KeyCode::F(3)]).await;
    for (width, height) in [(47, 10), (200, 30), (90, 14)] {
        let resized = draw(&mut app, width, height);
        assert!(
            resized.lines().nth(1).unwrap().contains("ITEM_PICKUP"),
            "{resized}"
        );
    }
    keys(&mut app, &[KeyCode::F(3), KeyCode::BackTab]).await;
    assert_eq!(draw(&mut app, 200, 21), last);
    // The title scrolls away, the selected HEX byte stays highlighted.
    assert_eq!(highlighted(&mut app, MATCH_BG), "12");
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/event")
    );
    app.key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::SHIFT))
        .await
        .unwrap();
    flush(&mut app).await;
    assert!(!draw(&mut app, 200, 21).contains("LAST_FIELD"));
    input(&mut app, KeyCode::Right).await;
    for (width, height) in [(200, 21), (140, 16), (230, 25)] {
        let screen = draw(&mut app, width, height);
        assert!(screen.contains("\"FIRE_WEAPON\""), "{width} × {height}");
    }
    input(&mut app, KeyCode::Up).await;
    assert!(draw(&mut app, 140, 16).contains("\"entity_id\": 1"));
}

#[tokio::test]
async fn activity_filter_is_scoped_to_the_event_including_player_zero() {
    let mut app = app().await;
    add_packet(&mut app, OA, snapshot()).await;
    add(
        &mut app,
        OA,
        "SVC_SNAPSHOT",
        json!({"snapshot":{"player":{"entity_id":0}}}),
    )
    .await;
    for key in [
        KeyCode::Char('a'),
        KeyCode::Home,
        KeyCode::Right,
        KeyCode::Up,
    ] {
        input(&mut app, key).await;
    }
    assert_eq!(app.json_navigator.selected_id(), Some(0));
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), Some((OA, 0)));
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("Angel · Lightning Gun"), "{screen}");
    assert!(!screen.contains("Dark · SHOTGUN"));
    assert!(screen.contains("Clear filter"));
    let bytes = highlighted(&mut app, MATCH_BG);
    assert!(bytes.contains("cd") && !bytes.contains("ab"));
    // The full unmodified packet, including the other player, is still inspectable.
    assert!(!screen.contains("\"name\": \"Dark\""));
    input(&mut app, KeyCode::Right).await;
    assert!(draw(&mut app, 200, 30).contains("\"name\": \"Dark\""));
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.filter_target(), Some((OA, 0)));
    assert!(draw(&mut app, 200, 30).contains("Inspect packet"));
    input(&mut app, KeyCode::Char('a')).await;
    assert!(draw(&mut app, 200, 30).contains("2 packets"));
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::Esc).await;
    assert!(draw(&mut app, 200, 30).contains("Dark · SHOTGUN"));
}

#[tokio::test]
async fn idle_activity_clears_stale_details_and_ignores_outgoing_moves() {
    let mut app = app().await;
    let mut idle = Packet::default();
    idle.set_packet_name("CLC_MOVE".into());
    idle.set_type(PacketType::Outgoing);
    idle.set_json(json!({"server_id":120}).to_string());
    add_packet(&mut app, OA, idle.clone()).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 180, 24);
    assert!(
        screen.contains("Waiting for events") && screen.contains("idle moves/s"),
        "{screen}"
    );
    assert!(!screen.contains("server_id"));
    add_packet(&mut app, OA, snapshot()).await;
    add_packet(&mut app, OA, idle).await;
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/event")
    );
    for (width, height) in [(12, 4), (60, 12), (104, 24)] {
        draw(&mut app, width, height);
    }
}

#[tokio::test]
async fn activity_toggle_does_not_intercept_search_or_unrelated_plugins() {
    let mut app = app().await;
    add(&mut app, "no-source", "TEST_PACKET", json!({"value":123})).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 180, 24);
    assert!(screen.contains("LOG OUTPUT") && !screen.contains("Activity"));
    add_packet(&mut app, OA, snapshot()).await;
    for key in ['o', '/', 'a'] {
        input(&mut app, KeyCode::Char(key)).await;
    }
    assert!(draw(&mut app, 180, 24).contains("/a"));
    for _ in 0..2 {
        input(&mut app, KeyCode::Esc).await;
    }
    assert!(draw(&mut app, 180, 24).contains("PACKETS"));
}

#[tokio::test]
async fn entering_the_latest_live_event_does_not_lose_focus_to_a_queued_packet() {
    let mut app = app().await;
    add_packet(&mut app, OA, snapshot()).await;
    input(&mut app, KeyCode::Char('a')).await;
    let item = OutputItem::Packet(snapshot());
    app.append(OA, 0, vec![item]).await.unwrap();
    // A key can arrive after selection, before the next terminal tick.
    app.try_update_all().await.unwrap();
    input(&mut app, KeyCode::Right).await;
    assert!(app.json_navigator.holds_focus());
    add_packet(&mut app, OA, snapshot()).await;
    assert!(draw(&mut app, 200, 21).contains("Back to event"));
}

#[tokio::test]
async fn activity_separates_a_packed_id_an_inherited_slot_and_an_animation_flag() {
    use crate::plugins::ui::tui::theme::{FOCUS_BG, PIN_FG};
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_SNAPSHOT".into());
    packet.metadata.decompressed = true;
    packet.set_json(
        json!({"snapshot": {
            "player": {"entity_id": 0},
            "entities": [{
                "entity_id": 1, "torso_animation": "TORSO_STAND", "torso_animation_toggle": true,
                "object_type": "Player", "name": "Dark", "visibility": "ENTERED_VIEW"
            }]
        }})
        .to_string(),
    );
    // Keep the shared boundary bytes and offsets from snapshot 384.
    let mut body = vec![0; 51];
    body[0x16..=0x17].copy_from_slice(&[0x04, 0x60]);
    body[0x31..=0x32].copy_from_slice(&[0x2f, 0x5a]);
    packet.set_body(body);
    for (field, bits) in [
        ("entity_id", 178..188),
        ("torso_animation", 394..401),
        ("torso_animation_toggle", 401..402),
    ] {
        let path = format!("snapshot/entities/0/{field}");
        packet
            .metadata
            .offsets_info
            .insert(path.clone(), MetadataValue::from_bits(&bits));
        packet.metadata.bit_ranges.insert(path, bits);
    }
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let card = draw(&mut app, 240, 24);
    assert!(
        card.contains("APPEARED") && card.contains("0016–0017 → 01 00"),
        "{card}"
    );
    input(&mut app, KeyCode::Right).await;
    let id = draw(&mut app, 240, 24);
    assert!(id.contains("snapshot/entities/0/entity_id") && id.contains("Extracted 01 00"));
    assert!(highlighted(&mut app, FOCUS_BG).contains("04 0"));
    input(&mut app, KeyCode::Down).await;
    assert!(draw(&mut app, 240, 24).contains("Extracted 0B"));
    input(&mut app, KeyCode::Down).await;
    let toggle = draw(&mut app, 240, 24);
    assert!(toggle.contains("Extracted 01") && toggle.contains("1 bit  5A 01011010"));
    assert!(highlighted(&mut app, PIN_FG).ends_with(" 1"));
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Right).await;
    for _ in 0..3 {
        input(&mut app, KeyCode::Up).await;
    }
    input(&mut app, KeyCode::Right).await;
    let slot = draw(&mut app, 240, 24);
    assert!(
        slot.contains("snapshot/player/entity_id") && slot.contains("No bytes for field"),
        "{slot}"
    );
    let matched = highlighted(&mut app, MATCH_BG);
    assert!(matched.contains("Event") && matched.contains("04 0"));
}

#[tokio::test]
async fn packed_fields_select_distinct_bits_of_the_same_byte() {
    use crate::plugins::ui::tui::theme::PIN_FG;
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_SNAPSHOT".into());
    packet.set_body(vec![0xb2, 0x02]);
    packet.metadata.decompressed = true;
    packet.set_json(json!({"first":21,"second":0}).to_string());
    for (field, offset, bits) in [("first", 0, 5..10), ("second", 1, 10..16)] {
        packet.metadata.offsets_info.insert(
            field.into(),
            MetadataValue {
                offset,
                size: 2 - offset,
            },
        );
        packet.metadata.bit_ranges.insert(field.into(), bits);
    }
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Right).await;
    assert!(draw(&mut app, 200, 21).contains("5 bits  B2 10110010 02 00000010"));
    assert!(draw(&mut app, 200, 21).contains("Extracted 15"));
    assert_eq!(highlighted(&mut app, PIN_FG), "10110");
    let underline = buffer(&mut app, 200, 21)
        .content
        .into_iter()
        .filter(|cell| cell.modifier.contains(ratatui::style::Modifier::UNDERLINED))
        .map(|cell| cell.symbol().to_owned())
        .collect::<String>();
    assert_eq!(underline, "b2");
    input(&mut app, KeyCode::Down).await;
    assert!(draw(&mut app, 200, 21).contains("6 bits  02 00000010"));
    assert!(draw(&mut app, 200, 21).contains("Extracted 00"));
    assert_eq!(highlighted(&mut app, PIN_FG), "000000");
}

#[tokio::test]
async fn activity_map_includes_raw_server_info_after_the_selected_fields() {
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_GAMESTATE".into());
    packet.set_body(vec![0x13, 0x37, 0xcd, 0xef]);
    packet.set_json(json!({
        "gamestate": { "configstrings": [
            {"map":"oa_dm1","game_type":"FREE_FOR_ALL","max_clients":8,"value":"sv_hostname".repeat(90)}
        ]}
    }).to_string());
    packet.metadata.offsets_info.insert(
        "gamestate/configstrings/0/map".into(),
        MetadataValue { offset: 2, size: 2 },
    );
    add_packet(&mut app, OA, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let card = draw(&mut app, 200, 21);
    assert!(
        card.contains("oa_dm1")
            && card.contains("FREE_FOR_ALL")
            && card.contains("0000: 13 37 cd ef")
    );
    assert!(card.contains("sv_hostname") && card.contains("map · 0002–0003"));
    let bytes = highlighted(&mut app, MATCH_BG);
    assert!(bytes.contains("cd ef") && !bytes.contains("13 37"));
    input(&mut app, KeyCode::Right).await;
    let raw = draw(&mut app, 200, 21);
    assert!(raw.contains("sv_hostname") && raw.contains("13 37"));
    assert!(raw.contains("gamestate/configstrings/0/map"));
}

#[tokio::test]
async fn pinned_events_are_recorded_in_packet_mode_without_reset_noise() {
    let mut app = app().await;
    add(&mut app, OA, "OTHER", json!({"entity_id":0})).await;
    for code in [
        KeyCode::Right,
        KeyCode::Char('f'),
        KeyCode::Char('o'),
        KeyCode::Tab,
    ] {
        input(&mut app, code).await;
    }
    for _ in 0..2 {
        add_packet(&mut app, OA, snapshot()).await;
        add(
            &mut app,
            OA,
            "SVC_SNAPSHOT",
            json!({
                "snapshot":{"entities":[{"entity_id":0, "event":"NONE","event_counter":0}]}
            }),
        )
        .await;
    }
    let screen = draw(&mut app, 200, 26);
    assert!(screen.contains("Raw changes"));
    assert_eq!(screen.matches("Angel · Lightning Gun").count(), 2);
    assert!(!screen.contains("NONE") && !screen.contains("Dark · SHOTGUN"));
    input(&mut app, KeyCode::Char('h')).await;
    let raw = draw(&mut app, 200, 26);
    assert!(raw.contains("History") && !raw.contains("Angel · Lightning Gun"));
    input(&mut app, KeyCode::Char('H')).await;
    assert_eq!(
        draw(&mut app, 200, 26)
            .matches("Angel · Lightning Gun")
            .count(),
        2
    );
}

#[tokio::test]
async fn activity_marks_entry_exit_and_destruction_with_different_colors() {
    use crate::client::ActivityTransition;
    use crate::plugins::ui::tui::theme::activity_color;
    let mut app = app().await;
    add(
        &mut app,
        OA,
        "SVC_SNAPSHOT",
        json!({"snapshot":{"entities":[
            {"object_type":"Item","name":"Rocket","entity_id":80,"visibility":"ENTERED_VIEW"},
            {"object_type":"Item","name":"Rocket","entity_id":81,"visibility":"LEFT_VIEW"},
            {"object_type":"Item","name":"Armor","entity_id":82,"event":"ITEM_POP"},
            {"entity_id":0,"event":"FIRE_WEAPON","weapon":"SHOTGUN"}
        ]}}),
    )
    .await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = buffer(&mut app, 210, 24);
    for (mark, transition) in [
        ("+", ActivityTransition::Appeared),
        ("−", ActivityTransition::LeftView),
        ("×", ActivityTransition::Destroyed),
    ] {
        assert!(
            screen
                .content
                .iter()
                .any(|cell| cell.symbol() == mark && cell.fg == activity_color(transition))
        );
    }
}

async fn match_viewer() -> App {
    let mut app = app().await;
    let mut source = app.objects.source(OA).unwrap();
    source.list = |_| {
        [
            (0, "Player", "Angel"),
            (1, "Player", "Dark"),
            (90, "Item", "Lightning Gun"),
        ]
        .into_iter()
        .map(|(id, kind, name)| crate::client::ObjectRow {
            id,
            kind,
            name: name.into(),
            position: None,
        })
        .collect()
    };
    source.inspect = |_, id| {
        Some(json!({
            "entity_id": id,
            "object_type": if id == 90 { "Item" } else { "Player" },
            "name": match id {0 => "Angel", 1 => "Dark", _ => "Lightning Gun"},
        }))
    };
    app.objects.test_source(OA, source);
    app
}

#[tokio::test]
async fn object_range_decodes_archived_states_and_events_without_spilling_private_fields() {
    use crate::client::objects::PacketObjects;
    use crate::plugins::ui::tui::components::log_viewer::TimeRange;
    use std::collections::BTreeSet;

    let mut app = match_viewer().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let source = app.objects.source(OA).unwrap();
    let context = SharedContext::default();
    for ms in 0..96 {
        let mut packet = snapshot();
        packet.set_body(vec![0; 14_000]);
        let mut captured =
            PacketObjects::capture(source, None, &packet, Default::default(), &context).await;
        if ms == 0 {
            packet.set_opcode(PacketOpcode::Text("connect".into()));
            captured.states[0].0.name = "private".into();
        }
        app.log_viewer
            .push(
                &mut app.objects,
                OA,
                ms,
                OutputItem::Packet(packet),
                Some(captured),
            )
            .await;
    }
    let log = &app.log_viewer;
    assert!(log.history.usage().1 > 0);
    let key = (OA, 0);
    let range = |start, end| {
        log.object_history(TimeRange { start, end })
            .collect(&BTreeSet::from([key]), 256, || false)
            .unwrap()
    };
    let cold = range(2, 4);
    assert_eq!(cold.rows.len(), 2);
    assert_eq!(cold.rows[&key].name, "Angel");
    assert_eq!(cold.rows[&key].kind, "Player");
    assert_eq!(cold.traces[&key].events.len(), 3);
    assert_eq!(cold.traces[&key].events[0].0, 4);
    assert_eq!(cold.traces[&key].events[2].0, 2);
    let private = range(0, 0);
    assert!(private.rows[&key].name.is_empty());
    assert!(
        private.traces[&key]
            .samples
            .iter()
            .all(|(_, fields)| fields.is_empty())
    );
}

#[tokio::test]
async fn excluding_the_filtered_player_keeps_the_other_event_and_the_whole_snapshot() {
    let mut app = match_viewer().await;
    add_packet(&mut app, OA, snapshot()).await;
    for ch in ['a', 'o', 'f'] {
        input(&mut app, KeyCode::Char(ch)).await;
    }
    assert_eq!(app.log_viewer.filter_target(), Some((OA, 0)));
    for ch in ['o', 'x', 'o'] {
        input(&mut app, KeyCode::Char(ch)).await;
    }
    assert!(app.log_viewer.filter_target().is_none());
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("1 event") && screen.contains("1 excluded"));
    assert!(highlighted(&mut app, EXCLUDED_FG).contains("1 excluded"));
    assert!(screen.contains("Dark · SHOTGUN") && !screen.contains("ITEM_PICKUP"));
    assert!(highlighted(&mut app, MATCH_BG).contains("12"));
    add_packet(&mut app, OA, snapshot()).await;
    assert!(draw(&mut app, 200, 30).contains("2 events"));
    input(&mut app, KeyCode::Char('a')).await;
    let raw = draw(&mut app, 200, 30);
    for value in ["ITEM_PICKUP", "FIRE_WEAPON", "ab cd ef 12"] {
        assert!(raw.contains(value), "{raw}");
    }
    assert_eq!(app.log_viewer.history.retained(), 2);
    input(&mut app, KeyCode::Char('a')).await;
    for key in [
        KeyCode::Char('o'),
        KeyCode::Char('e'),
        KeyCode::Enter,
        KeyCode::Esc,
    ] {
        input(&mut app, key).await;
    }
    let restored = draw(&mut app, 200, 30);
    assert!(restored.contains("4 events") && restored.contains("Angel · Lightning Gun"));
    assert!(!highlighted(&mut app, EXCLUDED_FG).contains("excluded"));
}

fn obituary() -> Value {
    json!({"snapshot":{"entities":[
        {"entity_id":0, "object_type":"Player", "name":"Angel", "flags":"DEAD", "life_change":"DIED"},
        {"entity_id":82, "object_type":"Event", "entity_type":73, "name":"OBITUARY",
         "killer_id":1, "killer_name":"Dark", "victim_id":0, "victim_name":"Angel", "means_of_death":"ROCKET"}
    ]}})
}

#[tokio::test]
async fn excluded_killer_keeps_one_death_for_the_visible_victim() {
    let mut app = match_viewer().await;
    input(&mut app, KeyCode::Char('o')).await;
    input(&mut app, KeyCode::Char(' ')).await;
    add(&mut app, OA, "SVC_SNAPSHOT", obituary()).await;
    input(&mut app, KeyCode::Down).await;
    input(&mut app, KeyCode::Char('x')).await;
    input(&mut app, KeyCode::Tab).await;
    let history = draw(&mut app, 200, 30);
    assert!(history.contains("Angel died · ROCKET") && !history.contains("Dark killed"));
    add(&mut app, OA, "SVC_SNAPSHOT", obituary()).await;
    let history = draw(&mut app, 200, 30);
    assert_eq!(history.matches("Angel died · ROCKET").count(), 2);
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("2 events") && screen.contains("Angel died · ROCKET"));
    assert!(!screen.contains("Dark") && !screen.contains("Killer"));
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/entity_type")
    );
    input(&mut app, KeyCode::Char('a')).await;
    assert!(draw(&mut app, 200, 30).contains("\"killer_name\": \"Dark\""));
    for key in [
        KeyCode::Char('a'),
        KeyCode::Char('o'),
        KeyCode::Char('e'),
        KeyCode::Enter,
        KeyCode::Esc,
    ] {
        input(&mut app, key).await;
    }
    let restored = draw(&mut app, 200, 30);
    assert!(restored.contains("2 events") && restored.contains("Killer"));
    // Both rows and the selected event card show the full report again.
    assert_eq!(restored.matches("Dark killed Angel · ROCKET").count(), 3);
    assert!(!restored.contains("Angel died"));
}

#[tokio::test]
async fn excluding_the_victim_or_all_players_hides_the_entire_obituary() {
    for exclude in ['x', 'X'] {
        let mut app = match_viewer().await;
        add(&mut app, OA, "SVC_SNAPSHOT", obituary()).await;
        for key in ['a', 'o', exclude, 'o'] {
            input(&mut app, KeyCode::Char(key)).await;
        }
        add(&mut app, OA, "SVC_SNAPSHOT", obituary()).await;
        let screen = draw(&mut app, 200, 30);
        assert!(screen.contains("No visible events"));
        assert!(!screen.contains("OBITUARY") && !screen.contains("Angel"));
        assert_eq!(app.log_viewer.history.retained(), 2);
    }
}

#[tokio::test]
async fn exclude_items_rebuilds_only_events_since_pin_and_keeps_unrelated_fire() {
    let mut app = match_viewer().await;
    add_packet(&mut app, OA, snapshot()).await;
    for ch in ['a', 'o', ' '] {
        input(&mut app, KeyCode::Char(ch)).await;
    }
    add_packet(&mut app, OA, snapshot()).await;
    input(&mut app, KeyCode::End).await;
    input(&mut app, KeyCode::Char('X')).await;
    input(&mut app, KeyCode::Tab).await;
    assert!(draw(&mut app, 200, 30).contains("Waiting for activity"));
    add_packet(&mut app, OA, snapshot()).await;
    input(&mut app, KeyCode::Esc).await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains("3 events") && screen.contains("Dark · SHOTGUN"));
    assert!(!screen.contains("ITEM_PICKUP"));
    for key in [KeyCode::Char('o'), KeyCode::Char('e'), KeyCode::Enter] {
        input(&mut app, key).await;
    }
    let history = draw(&mut app, 200, 30);
    // The full log remains visible behind the modal. Count only its right pane.
    let rows = history
        .lines()
        .filter(|line| {
            line.chars()
                .skip(100)
                .collect::<String>()
                .contains("Angel · Lightning Gun")
        })
        .count();
    assert_eq!(rows, 2);
    input(&mut app, KeyCode::Esc).await;
    assert!(draw(&mut app, 200, 30).contains("6 events"));
}

#[tokio::test]
async fn time_range_keeps_activity_filters_and_jumps_to_the_first_matching_event() {
    use crate::plugins::ui::tui::components::log_viewer::TimeRange;
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    for i in 0..100 {
        let mut packet = snapshot();
        packet.content.body.resize(12_000, i as u8);
        app.ingest(OA, i, vec![OutputItem::Packet(packet)]).await;
    }
    input(&mut app, KeyCode::Char('a')).await;
    app.log_viewer
        .set_range(Some(TimeRange { start: 5, end: 15 }));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 22);
    let selected = app.log_viewer.jump(7).unwrap();
    app.show_selection(selected).await.unwrap();
    assert_eq!(app.log_viewer.selected(), Some(7));
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/0/event")
    );
    let source = app.objects.source(OA).unwrap();
    app.apply_filter(Some((OA, 1, source))).await.unwrap();
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 11);
    let selected = app.log_viewer.jump(11).unwrap();
    app.show_selection(selected).await.unwrap();
    assert_eq!(app.log_viewer.selected(), Some(11));
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/event")
    );
    input(&mut app, KeyCode::Esc).await;
    finish_search(&mut app).await;
    assert!(app.log_viewer.history.query.range.is_none());
    assert_eq!(app.log_viewer.filter_target(), Some((OA, 1)));
    assert_eq!(app.log_viewer.history.count(1), 100);
    assert_eq!(app.log_viewer.selected(), Some(11));
}

#[tokio::test]
async fn history_activity_loads_a_cold_event_and_its_original_packet() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let items = (0..100)
        .map(|i| {
            let mut p = snapshot();
            p.content.body.resize(12000, i as u8);
            p.content.json = p.content.json.replace("Angel", &format!("Angel{i}"));
            OutputItem::Packet(p)
        })
        .collect();
    app.append(OA, 0, items).await.unwrap();
    flush(&mut app).await;
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    assert!(draw(&mut app, 200, 24).contains("Angel0"));
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/0/event")
    );
    let source = app.objects.source(OA).unwrap();
    app.apply_filter(Some((OA, 1, source))).await.unwrap();
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 100);
    input(&mut app, KeyCode::Home).await;
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/event")
    );
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(99));
}

/// A day at 20 snapshots and 20 commands per second, without a network or
/// wall-clock delays. Use --release --ignored --nocapture for measurements.
#[tokio::test]
#[ignore = "accelerated 24-hour history stress test"]
async fn history_24h_openarena() {
    use std::time::Instant;
    let mut app = app().await;
    let start = Instant::now();
    let mut idle = Packet::default();
    idle.set_type(PacketType::Outgoing);
    idle.set_packet_name("CLC_MOVE".into());
    idle.set_body(vec![0; 24]);
    let samples = 24 * 3600 * 20;
    let snapshot = snapshot();
    for i in 0..samples {
        let ms = 1_700_000_000_000 + i as i64 * 50;
        let mut p = snapshot.clone();
        p.content.json = p
            .content
            .json
            .replace("\"sequence\":101", &format!("\"sequence\":{i}"));
        let mut command = idle.clone();
        command.set_json(format!(
            r#"{{"usercmd":{{"server_time_ms":{ms},"input_changed":false}}}}"#
        ));
        for packet in [p, command] {
            app.log_viewer
                .push(&mut app.objects, OA, ms, OutputItem::Packet(packet), None)
                .await;
        }
    }
    let elapsed = start.elapsed();
    let history = &app.log_viewer.history;
    assert_eq!(history.error, None);
    assert_eq!(history.retained(), 2 * samples);
    assert_eq!(history.count(1), 2 * samples);
    let (hot, disk, pages) = history.usage();
    let search = Instant::now();
    app.log_viewer.filter(Some((OA, 1)));
    finish_search(&mut app).await;
    let search_time = search.elapsed();
    assert_eq!(app.log_viewer.history.count(0), samples);
    assert_eq!(app.log_viewer.history.count(1), samples);
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::Home).await;
    assert!(draw(&mut app, 190, 36).contains("FIRE_WEAPON"));
    assert_eq!(
        app.json_navigator.activity_path(),
        Some("snapshot/entities/1/event")
    );
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(2 * samples - 2));
    // Neither test ID has a live world. A recent interval must be usable
    // without re-decoding a day of old snapshots to resolve those IDs.
    let start = Instant::now();
    let end = 1_700_000_000_000 + (samples as i64 - 1) * 50;
    let history =
        app.log_viewer
            .object_history(crate::plugins::ui::tui::components::log_viewer::TimeRange {
                start: end - 9_999,
                end,
            });
    let key = (OA, 1);
    let window = history.collect(&[key].into(), 256, || false).unwrap();
    assert_eq!(window.rows.len(), 2);
    assert_eq!(window.traces[&key].events.len(), 200);
    println!(
        "measured rows={} hot_bytes={hot} disk_bytes={disk} pages={pages} ingestion_ms={} filter_ms={} range_ms={}",
        2 * samples,
        elapsed.as_millis(),
        search_time.as_millis(),
        start.elapsed().as_millis()
    );
}

#[tokio::test]
async fn history_cold_obituaries_apply_the_same_fallback_as_live_events() {
    let mut app = match_viewer().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let mut p = Packet::default();
    p.set_packet_name("SVC_SNAPSHOT".into());
    p.set_json(obituary().to_string());
    p.set_body(vec![0; 12000]);
    app.append(OA, 0, vec![OutputItem::Packet(p); 100])
        .await
        .unwrap();
    for code in [
        KeyCode::Char('o'),
        KeyCode::Down,
        KeyCode::Char('x'),
        KeyCode::Esc,
    ] {
        input(&mut app, code).await;
    }
    finish_search(&mut app).await;
    app.log_viewer.filter(Some((OA, 0)));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 100);
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::Home).await;
    let screen = draw(&mut app, 200, 30);
    assert!(
        screen.contains("Angel died · ROCKET") && !screen.contains("Dark killed"),
        "{screen}"
    );
    app.log_viewer.filter(Some((OA, 1)));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 0);
    // The full packet remains navigable with the excluded killer's ID.
    assert_eq!(app.log_viewer.history.count(0), 100);
}

#[tokio::test]
async fn activity_live_group_grows_until_chat_and_rebuilds_after_exclusion() {
    let mut app = match_viewer().await;
    let movement = |id: u64| {
        json!({"snapshot":{"entities":[{
            "entity_id": id, "object_type":"Player", "name": if id == 0 { "Angel" } else { "Dark" },
            "movement_change":"Running", "velocity_x":80
        }]}})
    };
    add(&mut app, OA, "SVC_SNAPSHOT", movement(0)).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert!(draw(&mut app, 240, 26).contains("Angel · Running"));
    for id in [1, 0, 1] {
        add(&mut app, OA, "SVC_SNAPSHOT", movement(id)).await;
        let screen = draw(&mut app, 240, 26);
        assert!(
            screen.contains(&format!("MOVEMENT ×{}", app.log_viewer.history.count(1))),
            "{screen}"
        );
    }
    input(&mut app, KeyCode::Enter).await;
    input(&mut app, KeyCode::Down).await;
    input(&mut app, KeyCode::Enter).await;
    input(&mut app, KeyCode::Down).await;
    add(&mut app, OA, "SVC_SNAPSHOT", movement(0)).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    let screen = draw(&mut app, 240, 26);
    assert!(
        screen.contains("▾ MOVEMENT ×5") && screen.contains("▾ Angel ×3"),
        "{screen}"
    );
    add(
        &mut app,
        OA,
        "SVC_SERVER_COMMAND",
        json!({"commands":[{"command":"chat","message":"hi"}]}),
    )
    .await;
    add(&mut app, OA, "SVC_SNAPSHOT", movement(1)).await;
    add(&mut app, OA, "SVC_SNAPSHOT", movement(1)).await;
    input(&mut app, KeyCode::End).await;
    let screen = draw(&mut app, 240, 26);
    assert!(
        screen.contains("MOVEMENT ×5") && screen.contains("CHAT") && screen.contains("MOVEMENT ×2"),
        "{screen}"
    );
    for ch in ['o', 'x', 'o'] {
        input(&mut app, KeyCode::Char(ch)).await;
    }
    let screen = draw(&mut app, 240, 26);
    assert_eq!(screen.matches("▸ MOVEMENT ×2").count(), 2, "{screen}");
    assert_eq!(app.log_viewer.history.count(1), 5);
    assert_eq!(app.log_viewer.history.count(0), 8);
}

#[tokio::test]
async fn activity_filtered_pages_keep_exact_event_and_break_at_reconnect() {
    let mut app = match_viewer().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let mut packet = snapshot();
    packet.content.body.resize(12_000, 0);
    for ms in 0..180 {
        if ms == 100 {
            app.log_viewer.history.reset_session(OA);
        }
        app.ingest(OA, ms, vec![OutputItem::Packet(packet.clone())])
            .await;
    }
    assert!(app.log_viewer.history.usage().1 > 0);
    let source = app.objects.source(OA).unwrap();
    app.apply_filter(Some((OA, 1, source))).await.unwrap();
    finish_search(&mut app).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 248, 26);
    assert!(
        screen.contains("FIRE_WEAPON ×100") && screen.contains("FIRE_WEAPON ×80"),
        "{screen}"
    );
    let selected = app.log_viewer.jump(57).unwrap();
    app.show_selection(selected).await.unwrap();
    for index in 57..=60 {
        assert_eq!(app.log_viewer.selected(), Some(index));
        assert_eq!(
            app.json_navigator.activity_path(),
            Some("snapshot/entities/1/event")
        );
        assert!(highlighted(&mut app, MATCH_BG).contains("12"));
        input(&mut app, KeyCode::Down).await;
    }
    input(&mut app, KeyCode::Left).await;
    assert_eq!(app.log_viewer.selected(), Some(99));
    input(&mut app, KeyCode::Left).await;
    input(&mut app, KeyCode::Left).await;
    input(&mut app, KeyCode::Left).await;
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(179));
}

#[tokio::test]
async fn activity_eviction_keeps_a_surviving_move_selected_inside_its_group() {
    let mut app = match_viewer().await;
    app.log_viewer.history.settings.mode = crate::plugins::utils::recording::Mode::Memory;
    app.log_viewer.history.settings.memory_mib = 1;
    let mut packet = Packet::default();
    packet.set_packet_name("SVC_SNAPSHOT".into());
    packet.set_json(json!({"snapshot":{"entities":[{"entity_id":0,"object_type":"Player","name":"Angel","movement_change":"Running","velocity_x":80}]}}).to_string());
    packet.set_body(vec![0; 12000]);
    for ms in 0..50 {
        app.ingest(OA, ms, vec![OutputItem::Packet(packet.clone())])
            .await;
    }
    input(&mut app, KeyCode::Char('a')).await;
    let selected = app.log_viewer.jump(45).unwrap();
    app.show_selection(selected).await.unwrap();
    let before = app.log_viewer.history.discarded();
    for ms in 50..60 {
        app.ingest(OA, ms, vec![OutputItem::Packet(packet.clone())])
            .await;
    }
    assert!(app.log_viewer.history.discarded() > before);
    let screen = draw(&mut app, 230, 64);
    assert!(
        screen.contains("▾ Angel") && screen.contains("Angel · Running"),
        "{screen}"
    );
    assert_eq!(app.log_viewer.selected(), Some(45));
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(46));
}
