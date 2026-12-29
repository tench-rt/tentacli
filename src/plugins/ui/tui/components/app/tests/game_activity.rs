use super::*;
use crate::plugins::ui::tui::theme::MATCH_BG;

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn activity_chat_shows_the_whole_decoded_message_and_zero_target() -> anyhow::Result<()> {
    use crate::plugins::games::wow::wotlk::{opcodes::Opcode, realm};

    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_opcode(Opcode::SMSG_MESSAGECHAT.into());
    packet.set_packet_name("SMSG_MESSAGECHAT".into());
    let mut body = vec![1]; // SAY
    body.extend(7u32.to_le_bytes()); // Common
    body.extend(10030u64.to_le_bytes());
    body.extend([0; 12]); // Reserved field and empty target GUID.
    body.extend(7u32.to_le_bytes());
    body.extend(b"321312\0\0");
    packet.set_body(body);
    let ctx = SharedContext::default();
    for mut proc in realm::Processors.get_processors() {
        proc.process(&mut packet, ctx.clone()).await?;
    }
    let mut data: Value = serde_json::from_str(&packet.content.json)?;
    data["object_names"] = json!({"10030":"Azwind"});
    packet.set_json(data.to_string());
    add_packet(&mut app, realm::PLUGIN_LABEL, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 230, 29);
    for field in [
        "Sender        Azwind (10030)",
        "Channel       SAY",
        "Language      Common",
        "Language ID   7",
        "Target        0",
        "Skip          0",
        "Message length 7",
        "Message       321312",
        "Chat tag      0",
    ] {
        assert_eq!(screen.matches(field).count(), 1, "{field} in {screen}");
    }
    assert_eq!(app.json_navigator.activity_path(), Some("message"));
    // The message spans two HEX rows, with no separator at the row boundary.
    let bytes = highlighted(&mut app, MATCH_BG).replace(' ', "");
    assert!(bytes.ends_with("33323133313200"), "{bytes}");
    Ok(())
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn activity_motion_reaches_the_pin_and_filter_even_after_paging() -> anyhow::Result<()> {
    use crate::plugins::games::uo::{config::Config, game::PLUGIN_LABEL, protocol};

    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let cfg: Config = toml::from_str(include_str!("../../../../../games/uo/connection.toml"))?;
    let dog = 0x4941;
    let mut frame = [
        0x77, 0, 0, 0x49, 0x41, 0, 217, 6, 62, 6, 59, 20, 2, 9, 1, 0, 3,
    ];
    let first = protocol::decode(&frame, PacketType::Incoming, &cfg)?;
    add_packet(&mut app, PLUGIN_LABEL, first).await;
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, dog)));
    input(&mut app, KeyCode::Char('o')).await;
    input(&mut app, KeyCode::Tab).await;
    for (serial, x) in [(0x41, 63), (0x42, 64)] {
        frame[4] = serial;
        frame[8] = x;
        let mut step = protocol::decode(&frame, PacketType::Incoming, &cfg)?;
        let mut row: Value = serde_json::from_str(&step.content.json)?;
        row.as_object_mut().unwrap().remove("entered_view");
        row["previous_position"] = json!({"x":1598, "y":1595, "z":20});
        step.set_json(row.to_string());
        add_packet(&mut app, PLUGIN_LABEL, step).await;
    }
    let screen = draw(&mut app, 200, 30);
    assert!(
        screen.contains("MOVE") && screen.contains("(1599, 1595, 20)"),
        "{screen}"
    );
    assert!(!screen.contains("(1600, 1595, 20)"));
    input(&mut app, KeyCode::Char('h')).await;
    assert!(!draw(&mut app, 200, 30).contains("(1599, 1595, 20)"));
    input(&mut app, KeyCode::Esc).await;
    app.apply_filter(None).await?;
    app.append(PLUGIN_LABEL, 1, test_rows(160)).await?;
    flush(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 3);
    let source = app.objects.source(PLUGIN_LABEL).unwrap();
    app.apply_filter(Some((PLUGIN_LABEL, dog, source))).await?;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 2);
    input(&mut app, KeyCode::Char('a')).await;
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.json_navigator.activity_path(), Some("x"));
    assert!(highlighted(&mut app, MATCH_BG).contains("06 3f"));
    app.apply_filter(None).await?;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 3);
    let screen = draw(&mut app, 245, 28);
    assert!(
        screen.contains("▸ MOVEMENT ×2") && screen.contains("2 objects"),
        "{screen}"
    );
    input(&mut app, KeyCode::Up).await;
    assert_eq!(app.json_navigator.activity_path(), Some("serial"));
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn activity_wow_restores_a_gossip_source_and_its_bytes_from_disk() -> anyhow::Result<()> {
    use crate::plugins::games::wow::wotlk::{opcodes::Opcode, realm};
    use crate::plugins::ui::tui::theme::FOCUS_BG;

    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let npc = 0xF130_0000_0A00_00CDu64;
    let mut packet = Packet::default();
    packet.set_opcode(Opcode::SMSG_GOSSIP_MESSAGE.into());
    packet.set_packet_name("SMSG_GOSSIP_MESSAGE".into());
    packet.set_body([&npc.to_le_bytes()[..], &[0; 16]].concat());
    let context = SharedContext::default();
    for mut processor in realm::Processors.get_processors() {
        processor.process(&mut packet, context.clone()).await?;
    }
    let label = realm::PLUGIN_LABEL;
    add_packet(&mut app, label, packet).await;
    app.append(label, 1, test_rows(120)).await?;
    flush(&mut app).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.log_viewer.history.count(1), 1);
    assert_eq!(app.log_viewer.selected(), Some(0));
    let screen = draw(&mut app, 200, 28);
    assert!(
        screen.contains("GOSSIP") && screen.contains("SMSG_GOSSIP_MESSAGE · source_guid"),
        "{screen}"
    );
    let highlight = highlighted(&mut app, MATCH_BG);
    assert!(
        highlight.contains("cd") && highlight.contains("f1"),
        "{highlight}"
    );
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(npc));
    assert!(highlighted(&mut app, FOCUS_BG).contains(&npc.to_string()));
    input(&mut app, KeyCode::Char('f')).await;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.filter_target(), Some((label, npc)));
    assert_eq!(app.log_viewer.history.count(1), 1);
    Ok(())
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn activity_uo_isolates_the_selected_item_in_a_vendor_packet() -> anyhow::Result<()> {
    use crate::plugins::games::uo::{
        config::Config, game::PLUGIN_LABEL, opcodes::Opcode, protocol,
    };

    let mut app = app().await;
    let cfg: Config = toml::from_str(include_str!("../../../../../games/uo/connection.toml"))?;
    let packet = protocol::request(
        Opcode::VENDOR_BUY,
        json!({
            "vendor": 42, "flags": 2, "items": [
                {"layer": 26, "serial": 0x4000_00ab, "amount": 2},
                {"layer": 26, "serial": 0x4000_00cd, "amount": 3}
            ]
        }),
        &cfg,
    )?;
    add_packet(&mut app, PLUGIN_LABEL, packet).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.log_viewer.history.count(1), 2);
    assert_eq!(app.json_navigator.activity_path(), Some("items/1/serial"));
    let screen = draw(&mut app, 230, 30);
    for field in [
        "Amount        3",
        "Vendor        42",
        "Layer         26",
        "Flags         2",
    ] {
        assert!(screen.contains(field), "{field} in {screen}");
    }
    let highlight = highlighted(&mut app, MATCH_BG);
    assert!(
        highlight.contains("cd") && !highlight.contains("ab"),
        "{highlight}"
    );
    input(&mut app, KeyCode::Up).await;
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(0x4000_00ab));
    input(&mut app, KeyCode::Char('f')).await;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 1);
    assert_eq!(app.log_viewer.history.count(1), 1);
    assert_eq!(app.json_navigator.activity_path(), Some("items/0/serial"));
    let highlight = highlighted(&mut app, MATCH_BG);
    assert!(
        highlight.contains("ab") && !highlight.contains("cd"),
        "{highlight}"
    );
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn activity_spell_name_and_hit_survive_paging_without_changing_the_wire_id()
-> anyhow::Result<()> {
    use crate::plugins::games::wow::wotlk::{opcodes::Opcode, realm};
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let mut packet = Packet::default();
    packet.set_opcode(Opcode::SMSG_SPELL_GO.into());
    packet.set_packet_name("SMSG_SPELL_GO".into());
    let mut body = vec![1, 42, 1, 42, 0];
    body.extend(2764u32.to_le_bytes());
    body.extend([0; 8]);
    body.push(1);
    // A hit GUID can be numerically identical to a spell. Only the GUID gets an object name.
    body.extend(2764u64.to_le_bytes());
    body.extend([0; 5]);
    packet.set_body(body);
    let ctx = SharedContext::default();
    for mut proc in realm::Processors.get_processors() {
        proc.process(&mut packet, ctx.clone()).await?;
    }
    let mut data: serde_json::Value = serde_json::from_str(&packet.content.json)?;
    data["object_names"] = json!({"42":"Azwind","2764":"Mana Wyrm"});
    data["spell_name"] = "Бросок".into();
    packet.set_json(data.to_string());
    assert_eq!(packet.field_bits("spell_id"), Some(40..72));
    let label = realm::PLUGIN_LABEL;
    add_packet(&mut app, label, packet).await;
    app.append(label, 1, test_rows(120)).await?;
    flush(&mut app).await;
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 220, 29);
    for expected in [
        "Бросок #2764 · Azwind → Mana Wyrm",
        "Name          Бросок",
        "Spell         2764",
        "Caster        Azwind (42)",
        "Hits          Mana Wyrm (2764)",
    ] {
        assert!(screen.contains(expected), "{expected} in {screen}");
    }
    assert_eq!(app.json_navigator.activity_path(), Some("spell_id"));
    assert!(highlighted(&mut app, MATCH_BG).contains("cc 0a 00 00"));
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn activity_late_player_name_updates_the_correct_archived_appearance_only()
-> anyhow::Result<()> {
    use crate::plugins::games::wow::wotlk::{opcodes::Opcode, realm};
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = realm::PLUGIN_LABEL;
    let mut enter = Packet::default();
    enter.set_opcode(Opcode::SMSG_UPDATE_OBJECT.into());
    enter.set_packet_name("SMSG_UPDATE_OBJECT".into());
    enter.set_body(vec![1, 0, 0, 0, 2, 1, 42, 4, 0, 0, 0]);
    let ctx = SharedContext::default();
    for mut proc in realm::Processors.get_processors() {
        proc.init(&mut *ctx.write().await)?;
        proc.process(&mut enter, ctx.clone()).await?;
    }
    add_packet(&mut app, label, enter.clone()).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert!(draw(&mut app, 200, 28).contains("Player #42"));
    app.append(label, 1, test_rows(125)).await?;
    flush(&mut app).await;
    let mut reply = Packet::default();
    reply.set_opcode(Opcode::SMSG_NAME_QUERY_RESPONSE.into());
    reply.set_packet_name("SMSG_NAME_QUERY_RESPONSE".into());
    reply.set_body(b"\x01\x2a\0Rowan\0\0\x01\x01\x01".to_vec());
    for mut proc in realm::Processors.get_processors() {
        proc.process(&mut reply, ctx.clone()).await?;
    }
    add_packet(&mut app, label, reply.clone()).await;
    assert_eq!(app.log_viewer.history.count(1), 1);
    let screen = draw(&mut app, 200, 28);
    assert!(screen.contains("Rowan · Player #42"), "{screen}");
    assert_eq!(app.json_navigator.activity_path(), Some("blocks/0/guid"));
    add_packet(&mut app, label, enter).await;
    app.log_viewer.history.reset_session(label);
    add_packet(&mut app, label, reply).await;
    assert_eq!(app.log_viewer.history.count(1), 2);
    input(&mut app, KeyCode::End).await;
    assert_eq!(
        app.json_navigator.activity.as_ref().unwrap().text,
        "Player #42"
    );
    input(&mut app, KeyCode::Home).await;
    assert!(
        app.json_navigator
            .activity
            .as_ref()
            .unwrap()
            .text
            .starts_with("Rowan · ")
    );
    Ok(())
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn activity_movement_expands_by_serial_and_preserves_packet_bytes_across_pages()
-> anyhow::Result<()> {
    use crate::plugins::games::uo::{config::Config, game::PLUGIN_LABEL, protocol};
    use crate::plugins::ui::tui::components::log_viewer::TimeRange;

    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let cfg: Config = toml::from_str(include_str!("../../../../../games/uo/connection.toml"))?;
    // The dogs share a name and alternate moves. A new arrival splits their routes.
    for i in 0..100u8 {
        let serial = if i == 80 { 0x43 } else { 0x41 + i % 2 };
        let frame = [
            0x77,
            0,
            0,
            0x49,
            serial,
            0,
            217,
            6,
            62 + i,
            6,
            59,
            20,
            2,
            9,
            1,
            0,
            3,
        ];
        let mut step = protocol::decode(&frame, PacketType::Incoming, &cfg)?;
        let mut row: Value = serde_json::from_str(&step.content.json)?;
        row["name"] = "Dog".into();
        if i != 80 {
            row.as_object_mut().unwrap().remove("entered_view");
            row["previous_position"] = json!({"x":1597 + i as u32, "y":1595, "z":20});
        }
        step.set_json(row.to_string());
        step.content.body.resize(12_000, 0);
        app.ingest(PLUGIN_LABEL, i.into(), vec![OutputItem::Packet(step)])
            .await;
    }
    input(&mut app, KeyCode::Char('a')).await;
    let screen = draw(&mut app, 260, 28);
    assert!(
        screen.contains("100 events")
            && screen.contains("▸ MOVEMENT ×80")
            && screen.contains("▸ MOVEMENT ×19"),
        "{screen}"
    );
    input(&mut app, KeyCode::Up).await;
    assert_eq!(app.log_viewer.selected(), Some(80));
    input(&mut app, KeyCode::Up).await;
    input(&mut app, KeyCode::Enter).await;
    let screen = draw(&mut app, 260, 28);
    assert_eq!(screen.matches("▸ Dog ×40").count(), 2, "{screen}");
    assert!(screen.contains("(1598, 1595, 20) → (1676, 1595, 20)"));
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(78));
    input(&mut app, KeyCode::Enter).await;
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(2));
    assert_eq!(app.json_navigator.activity_path(), Some("x"));
    assert!(highlighted(&mut app, MATCH_BG).contains("06 40"));
    input(&mut app, KeyCode::Right).await;
    assert!(app.json_navigator.holds_focus());
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.selected(), Some(2));
    input(&mut app, KeyCode::Left).await;
    assert_eq!(app.log_viewer.selected(), Some(78));
    input(&mut app, KeyCode::Char('f')).await;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.filter_target(), Some((PLUGIN_LABEL, 0x4941)));
    assert_eq!(app.log_viewer.history.count(1), 49);
    let screen = draw(&mut app, 260, 28);
    assert!(
        screen.contains("MOVEMENT ×49") && screen.contains("1 object"),
        "{screen}"
    );
    input(&mut app, KeyCode::Esc).await;
    app.log_viewer
        .set_range(Some(TimeRange { start: 13, end: 27 }));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(1), 15);
    let selected = app.log_viewer.jump(17).unwrap();
    app.show_selection(selected).await?;
    assert_eq!(app.log_viewer.selected(), Some(17));
    let screen = draw(&mut app, 260, 30);
    assert!(
        screen.contains("▾ MOVEMENT ×15") && screen.contains("▾ Dog ×8"),
        "{screen}"
    );
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.log_viewer.selected(), Some(19));
    input(&mut app, KeyCode::End).await;
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Char('a')).await;
    assert_eq!(app.log_viewer.history.count(0), 100);
    Ok(())
}
