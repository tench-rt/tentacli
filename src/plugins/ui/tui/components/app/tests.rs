use super::*;
#[cfg(all(
    feature = "barony",
    not(any(feature = "uo", feature = "wow-wotlk", feature = "oa"))
))]
use crate::plugins::games::barony as game;
#[cfg(all(
    feature = "cs16",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony",
        feature = "mindustry",
        feature = "terraria"
    ))
))]
use crate::plugins::games::cs16 as game;
#[cfg(all(
    feature = "mindustry",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony"
    ))
))]
use crate::plugins::games::mindustry as game;
#[cfg(all(
    feature = "necesse",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony",
        feature = "mindustry",
        feature = "terraria",
        feature = "tes3mp",
        feature = "cs16",
        feature = "windward"
    ))
))]
use crate::plugins::games::necesse as game;
#[cfg(all(feature = "oa", not(any(feature = "uo", feature = "wow-wotlk"))))]
use crate::plugins::games::openarena as game;
#[cfg(all(
    feature = "terraria",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony",
        feature = "mindustry"
    ))
))]
use crate::plugins::games::terraria as game;
#[cfg(all(
    feature = "tes3mp",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony",
        feature = "mindustry",
        feature = "terraria",
        feature = "cs16",
        feature = "windward"
    ))
))]
use crate::plugins::games::tes3mp as game;
#[cfg(feature = "uo")]
use crate::plugins::games::uo::game;
#[cfg(all(
    feature = "windward",
    not(any(
        feature = "uo",
        feature = "wow-wotlk",
        feature = "oa",
        feature = "barony",
        feature = "mindustry",
        feature = "terraria"
    ))
))]
use crate::plugins::games::windward as game;
#[cfg(all(not(feature = "uo"), feature = "wow-wotlk"))]
use crate::plugins::games::wow::wotlk::realm as game;
use crossterm::event::KeyModifiers;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use serde_json::{Value, json};

#[cfg(feature = "oa")]
mod activity;
#[cfg(feature = "barony")]
mod barony;
#[cfg(feature = "cs16")]
mod cs16;
#[cfg(any(feature = "wow-wotlk", feature = "uo"))]
mod game_activity;
mod help;
mod layout;
mod settings;

#[cfg(feature = "mindustry")]
mod mindustry;
#[cfg(feature = "necesse")]
mod necesse;
#[cfg(feature = "terraria")]
mod terraria;
#[cfg(feature = "tes3mp")]
mod tes3mp;
mod time;
#[cfg(feature = "windward")]
mod windward;

fn id_field() -> &'static str {
    if cfg!(feature = "uo") {
        "serial"
    } else if cfg!(feature = "wow-wotlk") {
        "guid"
    } else if cfg!(feature = "oa") {
        "entity_id"
    } else if cfg!(any(
        feature = "mindustry",
        feature = "necesse",
        feature = "terraria",
        feature = "cs16",
        feature = "tes3mp",
        feature = "windward"
    )) && !cfg!(feature = "barony")
    {
        "object_id"
    } else {
        "uid"
    }
}

async fn app() -> App {
    app_with_context(SharedContext::default()).await
}

impl App {
    async fn append(
        &mut self,
        label: ServerLabel,
        timestamp: i64,
        items: Vec<OutputItem>,
    ) -> anyhow::Result<()> {
        if self.ingest(label, timestamp, items).await {
            let selected = self.log_viewer.selected();
            self.show_selection(selected).await?;
        }
        Ok(())
    }

    async fn ingest(&mut self, label: ServerLabel, timestamp: i64, items: Vec<OutputItem>) -> bool {
        let mut moved = false;
        for item in items {
            moved |= self
                .log_viewer
                .push(&mut self.objects, label, timestamp, item, None)
                .await;
        }
        moved
    }
}

async fn app_with_context(context: SharedContext) -> App {
    let mut app = App::new("TENTACLI");
    app.objects = Objects::new(context);
    app.register_all(Arc::new(AsyncEventEmitter::new()))
        .await
        .unwrap();
    app
}

async fn flush(app: &mut App) {
    // Key input, selection and packet details travel through the component tree.
    for _ in 0..4 {
        assert!(app.try_update_all().await.unwrap().is_empty());
    }
}

async fn input(app: &mut App, key: KeyCode) {
    app.key(KeyEvent::new(key, KeyModifiers::NONE))
        .await
        .unwrap();
    flush(app).await;
}

async fn keys(app: &mut App, keys: &[KeyCode]) {
    for &code in keys {
        input(app, code).await;
    }
}

async fn add(app: &mut App, label: ServerLabel, name: &str, data: Value) {
    let mut packet = Packet::default();
    packet.set_packet_name(name.into());
    packet.set_json(data.to_string());
    add_packet(app, label, packet).await;
}

async fn add_packet(app: &mut App, label: ServerLabel, packet: Packet) {
    let item = OutputItem::Packet(packet);
    app.append(label, 0, vec![item]).await.unwrap();
    flush(app).await;
}

fn buffer(app: &mut App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let frame = terminal
        .draw(|frame| app.render(frame, frame.area()))
        .unwrap();
    frame.buffer.clone()
}

fn draw(app: &mut App, width: u16, height: u16) -> String {
    buffer(app, width, height)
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

fn highlighted(app: &mut App, color: Color) -> String {
    buffer(app, 200, 21)
        .content
        .iter()
        .filter(|cell| cell.bg == color)
        .map(|cell| cell.symbol())
        .collect()
}

#[tokio::test]
async fn packet_navigation_crosses_nested_edges_and_home_end_stay_in_the_packet() {
    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_packet_name("NESTED".into());
    packet.set_json(
        json!({
            "first": 101,
            "rows": [{"text": "wrap ".repeat(350), "value": 202}],
            "last": 303,
        })
        .to_string(),
    );
    let mut body = vec![0x11; 1024];
    body[1023] = 0xff;
    packet.set_body(body);
    for (field, offset) in [("first", 0), ("rows/0/value", 555), ("last", 1023)] {
        packet
            .metadata
            .offsets_info
            .insert(field.into(), MetadataValue { offset, size: 1 });
    }
    add_packet(&mut app, game::PLUGIN_LABEL, packet).await;
    let preview = draw(&mut app, 200, 21);
    assert!(preview.contains("\"first\": 101") && !preview.contains("\"last\": 303"));
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::End).await;
    assert!(draw(&mut app, 200, 21).contains("\"last\": 303"));
    input(&mut app, KeyCode::Left).await;
    add(&mut app, game::PLUGIN_LABEL, "NEXT", json!({"other": 1})).await;
    for code in [
        KeyCode::Home,
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Down,
    ] {
        input(&mut app, code).await;
    }
    let middle = draw(&mut app, 200, 21);
    assert!(middle.contains(" rows/0/value ") && middle.contains("\"value\": 202"));
    input(&mut app, KeyCode::Down).await;
    let bottom = draw(&mut app, 200, 21);
    assert!(bottom.contains(" last ") && bottom.contains("\"last\": 303"));
    assert!(bottom.contains("03f0:") && bottom.contains("11 ff"));
    for code in [KeyCode::Up, KeyCode::Right, KeyCode::Right, KeyCode::Home] {
        input(&mut app, code).await;
    }
    let first = draw(&mut app, 200, 21);
    assert!(first.contains(" first ") && first.contains("\"first\": 101"));
    assert!(first.contains("0000:") && first.lines().nth(2).unwrap().contains('{'));
    input(&mut app, KeyCode::End).await;
    let last = draw(&mut app, 200, 21);
    assert!(last.contains(" last ") && last.contains("03f0:"));
    assert_eq!(app.log_viewer.selected(), Some(0));
    input(&mut app, KeyCode::Left).await;
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(1));
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn serial_hex_must_identify_the_same_object_as_the_numeric_field() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    add(
        &mut app,
        label,
        "ITEM",
        json!({
            "serial":42, "serial_hex":"0x0000002A",
            "owner":7, "owner_hex":"0x0000002A", "amount":42, "amount_hex":"0x0000002A"
        }),
    )
    .await;
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.json_navigator.selected_id(), Some(42));
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), Some((label, 42)));
    let hits = highlighted(&mut app, crate::plugins::ui::tui::theme::MATCH_BG);
    assert_eq!(hits.matches("\"0x0000002A\"").count(), 1);
    assert!(!hits.contains("amount"));
    input(&mut app, KeyCode::Char('o')).await;
    assert!(draw(&mut app, 160, 28).contains("1 pinned"));
    input(&mut app, KeyCode::Char('c')).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    assert!(draw(&mut app, 160, 28).contains("0 pinned"));
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn uo_direction_and_running_use_opposite_ends_of_the_same_byte() {
    use crate::plugins::games::uo::{config::Config, opcodes::Opcode, protocol};
    use crate::plugins::ui::tui::theme::PIN_FG;

    let cfg: Config = toml::from_str(include_str!("../../../../games/uo/connection.toml")).unwrap();
    let packet = protocol::decode(
        &[Opcode::MOVE_REQUEST, 0x87, 42, 0, 0, 0, 0],
        PacketType::Outgoing,
        &cfg,
    )
    .unwrap();
    let mut app = app().await;
    add_packet(&mut app, game::PLUGIN_LABEL, packet).await;
    input(&mut app, KeyCode::Right).await;
    let direction = draw(&mut app, 200, 21);
    assert!(direction.contains(" direction ") && direction.contains("Extracted 07"));
    assert_eq!(highlighted(&mut app, PIN_FG), "111");
    input(&mut app, KeyCode::Down).await;
    let running = draw(&mut app, 200, 21);
    assert!(running.contains(" running ") && running.contains("Extracted 01"));
    assert_eq!(highlighted(&mut app, PIN_FG), "1");
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn filtered_query_highlights_only_the_matching_record_and_wire_bytes() {
    use crate::plugins::games::uo::{config::Config, opcodes::Opcode, protocol};
    use crate::plugins::ui::tui::theme::{HEX_HIGHLIGHT_BG, MATCH_BG, RECORD_BG};

    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    let serial = 0x401EAB21u32;
    let objects = (serial - 15..=serial)
        .map(|id| json!({"serial":id}))
        .collect::<Vec<_>>();
    let cfg: Config = toml::from_str(include_str!("../../../../games/uo/connection.toml")).unwrap();
    let packet =
        protocol::request(Opcode::OBJECT_PROPERTIES, json!({"objects":objects}), &cfg).unwrap();
    add_packet(&mut app, label, packet).await;
    add(&mut app, label, "EQUIP_ITEM", json!({"serial":serial})).await;
    for code in [KeyCode::Right, KeyCode::Char('f'), KeyCode::Up] {
        input(&mut app, code).await;
    }
    assert!(draw(&mut app, 200, 21).contains("Clear filter"));
    // Both the default view and navigation on the enclosing array show the
    // final matching record, even when it starts well below the first page.
    for navigation in [false, true] {
        if navigation {
            input(&mut app, KeyCode::Right).await;
            assert!(highlighted(&mut app, HEX_HIGHLIGHT_BG).contains("40 1e ab 20"));
        }
        let hits = highlighted(&mut app, MATCH_BG);
        assert!(hits.contains("\"serial\": 1075751713"), "{hits}");
        assert!(hits.contains("40 1e ab 21"), "{hits}");
        assert!(!hits.contains("40 1e ab 20"));
        let record = highlighted(&mut app, RECORD_BG);
        assert!(hits.contains("\"0x401EAB21\""), "{hits}");
        assert!(!hits.contains("0x401EAB20"));
        assert_eq!(record.matches("serial_hex").count(), 1);
    }
    input(&mut app, KeyCode::Esc).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    assert!(highlighted(&mut app, MATCH_BG).is_empty());
}

#[tokio::test]
async fn unpinning_a_filtered_object_restores_the_log_even_if_it_left_view() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    let field = id_field();
    add(&mut app, label, "OTHER", json!({field:9})).await;
    add(&mut app, label, "REMOVE", json!({field:10})).await;
    for code in [
        KeyCode::Right,
        KeyCode::Char('f'),
        KeyCode::Char('o'),
        KeyCode::Tab,
    ] {
        input(&mut app, code).await;
    }
    let screen = draw(&mut app, 160, 28);
    assert!(
        screen.contains("Waiting for object") && screen.contains("0x0000000A"),
        "{screen}"
    );
    input(&mut app, KeyCode::Char(' ')).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    input(&mut app, KeyCode::Esc).await;
    assert!(draw(&mut app, 160, 28).contains("OTHER"));
}

#[tokio::test]
async fn large_packet_batch_selects_the_last_packet_without_blocking() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    let field = id_field();
    let items = (1..=128)
        .map(|serial| {
            let mut packet = Packet::default();
            packet.set_json(json!({field: serial}).to_string());
            OutputItem::Packet(packet)
        })
        .collect::<Vec<_>>();
    app.append(label, 0, items).await.unwrap();
    tokio::time::timeout(Duration::from_secs(2), flush(&mut app))
        .await
        .unwrap();
    assert!(draw(&mut app, 160, 28).contains(&format!("\"{field}\": 128")));
    input(&mut app, KeyCode::Up).await;
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(127));
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn filtered_player_update_keeps_the_cursor_visible_in_json_and_hex() {
    use crate::plugins::games::wow::wotlk::opcodes::Opcode;
    use crate::plugins::games::wow::wotlk::realm::{PLUGIN_LABEL, object::ObjectProcessor};
    use crate::plugins::ui::tui::theme::{FOCUS_BG, MATCH_BG};
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    // One Values block, packed GUID 10030, 42 mask words. Player flags
    // occupy slot 150, the only updated value in this packet.
    let mut body = vec![1, 0, 0, 0, 0, 3, 0x2e, 0x27, 42];
    body.resize(9 + 42 * 4, 0);
    body[9 + 150 / 8] = 1 << (150 % 8);
    body.extend(0_u32.to_le_bytes());
    let mut encoder = ZlibEncoder::new(
        (body.len() as u32).to_le_bytes().to_vec(),
        Compression::fast(),
    );
    encoder.write_all(&body).unwrap();
    let mut packet = Packet::default();
    let encoded = encoder.finish().unwrap();
    let wire_size = encoded.len() + 4;
    packet.set_packet_size(wire_size);
    packet.set_body(encoded.clone());
    let opcode = Opcode::SMSG_COMPRESSED_UPDATE_OBJECT;
    packet.set_opcode(opcode.into());
    let mut handler = ObjectProcessor
        .get_handlers(&packet.metadata.opcode, &CtxMap::default())
        .unwrap()
        .remove(0);
    handler
        .handle(&mut packet, SharedContext::default())
        .await
        .unwrap();
    assert_eq!(packet.content.body, body);
    assert_eq!(packet.metadata.packet_size, wire_size);
    assert!(packet.metadata.decompressed);
    for mut broken in [encoded[..3].to_vec(), encoded] {
        broken[0] ^= 1;
        let mut bad = Packet::default();
        bad.set_body(broken);
        assert!(
            handler
                .handle(&mut bad, SharedContext::default())
                .await
                .is_err()
        );
        assert!(!bad.metadata.decompressed && bad.metadata.offsets_info.is_empty());
    }
    let offsets = &packet.metadata.offsets_info;
    let flags = &offsets["blocks/0/update_data/player_fields/Flags"];
    assert_eq!((flags.offset, flags.size), (0xB1, 4));
    let update = &offsets["blocks/0/update_data"];
    assert_eq!((update.offset, update.size), (8, body.len() - 8));
    let mut app = app().await;
    add_packet(&mut app, PLUGIN_LABEL, packet).await;
    assert!(draw(&mut app, 200, 21).contains("DECOMPRESSED"));
    let guid = [
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Down,
    ];
    for code in guid {
        input(&mut app, code).await;
    }
    assert_eq!(app.json_navigator.selected_id(), Some(10030));
    input(&mut app, KeyCode::Char('f')).await;
    for code in guid {
        input(&mut app, code).await;
    }
    let selected = highlighted(&mut app, FOCUS_BG);
    assert!(
        selected.contains("10030") && selected.contains("03 2e 27"),
        "{selected}"
    );
    input(&mut app, KeyCode::Down).await;
    assert!(highlighted(&mut app, FOCUS_BG).contains("2a 00 00"));
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Right).await;
    let cursor = highlighted(&mut app, FOCUS_BG);
    assert!(
        cursor.contains("\"Flags\": 0") && cursor.ends_with("00 00 00 00"),
        "{cursor}"
    );
    let hits = highlighted(&mut app, MATCH_BG);
    assert!(hits.contains("10030") && hits.contains("03 2e 27"));
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn repeated_packed_guids_highlight_only_the_matching_elements_and_bytes() {
    use crate::plugins::games::wow::wotlk::realm::PLUGIN_LABEL;
    use crate::plugins::ui::tui::theme::{HEX_HIGHLIGHT_BG, MATCH_BG};

    let mut app = app().await;
    let mut packet = Packet::default();
    packet.set_json(json!({"guids":[7,42,13,42], "spell_id":42}).to_string());
    // Each packed GUID has one mask byte followed by the low byte.
    packet.set_body(vec![1, 7, 1, 42, 1, 13, 1, 42, 42]);
    for i in 0..4 {
        packet.metadata.offsets_info.insert(
            format!("guids/{i}"),
            MetadataValue {
                offset: 2 * i,
                size: 2,
            },
        );
    }
    add_packet(&mut app, PLUGIN_LABEL, packet).await;
    for code in [
        KeyCode::Right,
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Char('f'),
        KeyCode::Right,
    ] {
        input(&mut app, code).await;
    }
    let hits = highlighted(&mut app, MATCH_BG);
    assert_eq!(hits.matches("01 2a").count(), 2);
    assert!(hits.contains("4242") && !hits.contains("spell_id"));
    let cursor = highlighted(&mut app, HEX_HIGHLIGHT_BG);
    assert!(cursor.contains("01 07") && cursor.contains("01 0d"));
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn filter_from_update_object_keeps_only_the_selected_wow_guid() {
    use crate::plugins::games::wow::wotlk::realm::{PLUGIN_LABEL, object::PackedGuid};

    let mut app = app().await;
    let guid = PackedGuid(0xf130000123456789);
    add(&mut app, PLUGIN_LABEL, "FIRST_UNIT", json!({"guid":1})).await;
    add(&mut app, PLUGIN_LABEL, "SPEED", json!({"target_guid":guid})).await;
    add(&mut app, PLUGIN_LABEL, "LEAVE", json!({"guids":[guid]})).await;
    add(
        &mut app,
        PLUGIN_LABEL,
        "UPDATE_OBJECT",
        json!({"blocks_amount":2, "blocks":[{"guid":1}, {"guid":guid, "object_type_id":"Unit"}]}),
    )
    .await;
    for code in [KeyCode::Right, KeyCode::Down, KeyCode::Right, KeyCode::Down] {
        input(&mut app, code).await;
    }
    assert_eq!(app.json_navigator.selected_id(), None);
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(guid.0));
    input(&mut app, KeyCode::Char('f')).await;
    let screen = draw(&mut app, 160, 28);
    assert!(screen.contains("0xF130000123456789"), "{screen}");
    for name in ["UPDATE_OBJECT", "SPEED", "LEAVE"] {
        assert!(screen.contains(name), "{screen}");
    }
    assert!(!screen.contains("FIRST_UNIT"));
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn filter_can_move_between_guids_in_the_same_packet() {
    let label = crate::plugins::games::wow::wotlk::realm::PLUGIN_LABEL;
    let mut app = app().await;
    add(&mut app, label, "CASTER", json!({"guid":17})).await;
    add(&mut app, label, "VICTIM", json!({"guid":42})).await;
    add(
        &mut app,
        label,
        "SPELL",
        json!({"caster_guid":17,"target_guid":42,"spell_id":17}),
    )
    .await;
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    input(&mut app, KeyCode::Right).await;
    assert!(draw(&mut app, 176, 26).contains("Filter packets 0x00000011"));
    assert!(draw(&mut app, 100, 26).contains("F  Filter packets"));
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), Some((label, 17)));
    let screen = draw(&mut app, 176, 26);
    assert!(screen.contains("CASTER") && !screen.contains("VICTIM"));
    input(&mut app, KeyCode::Right).await;
    assert!(draw(&mut app, 176, 26).contains("F  Clear filter"));
    input(&mut app, KeyCode::Down).await;
    assert!(draw(&mut app, 176, 26).contains("Filter packets 0x0000002A"));
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), Some((label, 42)));
    let screen = draw(&mut app, 176, 26);
    assert!(!screen.contains("CASTER") && screen.contains("VICTIM"));
    for code in [
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Down,
        KeyCode::Char('f'),
    ] {
        input(&mut app, code).await;
    }
    assert_eq!(app.json_navigator.selected_id(), None);
    assert_eq!(app.log_viewer.filter_target(), Some((label, 42)));
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn object_filter_navigates_original_packets_and_follows_new_references() {
    let mut app = app().await;
    let label = game::PLUGIN_LABEL;
    add(&mut app, label, "FIRST", json!({"mobile":{"serial":42}})).await;
    add(&mut app, "other", "FOREIGN", json!({"serial":42})).await;
    add(&mut app, label, "COUNT", json!({"x":42,"amount":42})).await;
    add(&mut app, label, "LONGER", json!({"serial":142})).await;
    add(&mut app, label, "SOURCE", json!({"serial":7})).await;
    add(&mut app, label, "EFFECT", json!({"source":7,"target":42})).await;
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(7));
    input(&mut app, KeyCode::Char('f')).await;
    let screen = draw(&mut app, 160, 28);
    assert!(screen.contains("SOURCE") && !screen.contains("FIRST"));
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Down).await;
    assert_eq!(app.json_navigator.selected_id(), Some(42));
    input(&mut app, KeyCode::Char('F')).await;
    add(&mut app, label, "NEW", json!({"owner":42})).await;
    add(&mut app, label, "OTHER", json!({"serial":5})).await;
    let screen = draw(&mut app, 160, 28);
    for name in ["FIRST", "EFFECT", "NEW", "0x0000002A"] {
        assert!(screen.contains(name), "{screen}");
    }
    for name in ["FOREIGN", "COUNT", "LONGER", "OTHER", "SOURCE"] {
        assert!(!screen.contains(name), "{screen}");
    }
    input(&mut app, KeyCode::End).await;
    assert!(draw(&mut app, 160, 28).contains("\"owner\": 42"));
    input(&mut app, KeyCode::Char('f')).await;
    assert_eq!(app.log_viewer.filter_target(), None);
    assert!(draw(&mut app, 160, 28).contains("FOREIGN"));
    input(&mut app, KeyCode::Down).await;
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(5));
}

#[tokio::test]
async fn object_modal_preserves_json_focus_and_yields_to_server_choices() {
    let mut app = app().await;
    add(&mut app, game::PLUGIN_LABEL, "OBJECT", json!({"serial":42})).await;
    input(&mut app, KeyCode::Right).await;
    input(&mut app, KeyCode::Char('o')).await;
    assert!(draw(&mut app, 150, 25).contains("Object Viewer"));
    input(&mut app, KeyCode::Char('/')).await;
    for c in "foq".chars() {
        input(&mut app, KeyCode::Char(c)).await;
    }
    assert!(!app.shutdown.is_cancelled());
    assert!(draw(&mut app, 150, 25).contains("/foq"));
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::Esc).await;
    assert!(app.json_navigator.holds_focus());
    assert!(!app.objects.holds_focus());
    app.emit_down(ChoicesEvent(ChoiceItems(Arc::new(vec!["Choice".into()]))))
        .await
        .unwrap();
    flush(&mut app).await;
    input(&mut app, KeyCode::Char('O')).await;
    assert!(app.modal.holds_focus());
    assert!(!app.objects.holds_focus());
    for (width, height) in [(12, 4), (60, 12), (104, 24)] {
        draw(&mut app, width, height);
    }
}

async fn finish_search(app: &mut App) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while app.log_viewer.history.searching() {
            if app.poll_history() {
                let key = app.log_viewer.selected();
                app.show_selection(key).await.unwrap();
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    flush(app).await;
    assert_eq!(app.log_viewer.history.error, None);
}

fn test_rows(n: usize) -> Vec<OutputItem> {
    (0..n)
        .map(|i| {
            let id = if i == 0 || i == 70 { 42 } else { 500 + i };
            let field = id_field();
            let mut p = Packet::default();
            p.set_packet_name(format!("ROW_{i:04}"));
            p.set_body(vec![(i % 256) as u8; 12_000]);
            p.set_json(json!({field:id,"nested":{field:id},"index":i}).to_string());
            p.metadata
                .offsets_info
                .insert("index".into(), MetadataValue { offset: 1, size: 1 });
            OutputItem::Packet(p)
        })
        .collect()
}

#[tokio::test]
async fn history_older_pages_keep_original_times_ids_and_unique_filter_matches() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = game::PLUGIN_LABEL;
    app.append(label, 1_700_000_000_123, test_rows(160))
        .await
        .unwrap();
    flush(&mut app).await;
    assert_eq!(app.log_viewer.history.retained(), 160);
    assert_eq!(app.log_viewer.selected(), Some(159));
    input(&mut app, KeyCode::Home).await;
    let screen = draw(&mut app, 200, 30);
    assert!(screen.contains(".123][RECV]: ROW_0000"), "{screen}");
    assert!(screen.contains("\"index\": 0"));
    input(&mut app, KeyCode::Right).await;
    assert_eq!(app.json_navigator.selected_id(), Some(42));
    input(&mut app, KeyCode::Char('f')).await;
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 2);
    assert_eq!(app.log_viewer.selected(), Some(0));
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(70));
    assert!(draw(&mut app, 200, 30).contains("\"index\": 70"));
    input(&mut app, KeyCode::Esc).await;
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(159));
    for _ in 0..55 {
        input(&mut app, KeyCode::Up).await;
    }
    assert_eq!(app.log_viewer.selected(), Some(104));
    assert!(draw(&mut app, 200, 30).contains("\"index\": 104"));
}

#[tokio::test]
async fn history_memory_mode_expires_rows_but_preserves_their_original_numbers() {
    use crate::plugins::utils::recording::Mode;
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    app.log_viewer.history.settings.mode = Mode::Memory;
    app.append(game::PLUGIN_LABEL, 0, test_rows(400))
        .await
        .unwrap();
    flush(&mut app).await;
    let expired = app.log_viewer.history.discarded();
    assert!(expired > 350);
    assert!(draw(&mut app, 200, 20).contains("older entries expired"));
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(expired));
    input(&mut app, KeyCode::Up).await;
    assert_eq!(app.log_viewer.selected(), Some(399));
}

#[tokio::test]
async fn save_dialog_keeps_receiving_packets_and_never_replaces_files() {
    use crate::plugins::utils::recording::{Capture, Recorder, Settings};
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
    let ctx = SharedContext::default();
    ctx.write().await.insert(recorder.clone());
    app.save.recorder = Some(recorder.clone());
    let mut capture = Capture::new(&*ctx.read().await, "session-test").unwrap();
    let mut p = Packet::default();
    p.set_packet_name("WORLD".into());
    capture.prepare(&p, &ctx).await;
    capture.commit(&p);
    for pass in 0..2 {
        app.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL))
            .await
            .unwrap();
        assert!(draw(&mut app, 155, 28).contains("Save session"));
        for c in dir.path().join("quick.ten").to_str().unwrap().chars() {
            input(&mut app, KeyCode::Char(c)).await;
        }
        add_packet(&mut app, game::PLUGIN_LABEL, p.clone()).await;
        input(&mut app, KeyCode::Enter).await;
        app.save.poll(true).await;
        let screen = draw(&mut app, 155, 28);
        assert!(
            screen.contains(if pass == 0 {
                "Session saved"
            } else {
                "Save failed"
            }),
            "{screen}"
        );
        input(&mut app, KeyCode::Esc).await;
        assert!(!app.save.open);
        assert!(!app.shutdown.is_cancelled());
    }
    assert_eq!(app.log_viewer.history.retained(), 2);
    recorder.finish(worker).await.unwrap();
    let reader = crate::plugins::utils::session::ten::Reader::open(
        std::fs::File::open(dir.path().join("quick.ten")).unwrap(),
    )
    .unwrap();
    assert!(!reader.recovered());
}

#[tokio::test]
async fn history_preserves_cold_selection_when_a_new_page_cannot_be_written() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = game::PLUGIN_LABEL;
    app.append(label, 0, test_rows(100)).await.unwrap();
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(0));
    // Simulate insufficient disk space on just the next group of pages.
    app.log_viewer.history.settings.disk_mib = 0;
    app.append(label, 1, test_rows(20)).await.unwrap();
    assert!(app.log_viewer.history.error.is_some());
    let expired = app.log_viewer.history.discarded();
    assert!(expired > 0 && expired < 30);
    app.log_viewer.history.settings.disk_mib = 1;
    app.append(label, 2, test_rows(120)).await.unwrap();
    assert_eq!(app.log_viewer.history.discarded(), expired);
    assert_eq!(app.log_viewer.history.count(0), 240 - expired);
    assert_eq!(app.log_viewer.selected(), Some(0));
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(239));
    input(&mut app, KeyCode::Home).await;
    assert!(draw(&mut app, 200, 30).contains("ROW_0000"));
}

#[tokio::test]
async fn history_rotates_full_files_without_renumbering_search_results() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    app.log_viewer.history.settings.disk_mib = 1;
    let label = game::PLUGIN_LABEL;
    let mut rows = test_rows(220);
    // Distinct payloads force rotation even with compression enabled.
    let mut words = (0..).map(|i: u32| i.wrapping_mul(2654435761).to_le_bytes());
    for row in &mut rows {
        let OutputItem::Packet(packet) = row else {
            unreachable!()
        };
        let (chunks, _) = packet.content.body.as_chunks_mut::<4>();
        for chunk in chunks {
            *chunk = words.next().unwrap();
        }
    }
    app.append(label, 0, rows).await.unwrap();
    let first = app.log_viewer.history.discarded();
    assert!(first > 1 && first < 180);
    assert_eq!(app.log_viewer.history.count(0), 220 - first);
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(first));
    app.log_viewer.filter(Some((label, 501)));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 0);
    let id = first + usize::from(first == 70);
    app.log_viewer.filter(Some((label, 500 + id as u64)));
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 1);
    assert_eq!(app.log_viewer.selected(), Some(id));
    assert!(draw(&mut app, 200, 30).contains(&format!("ROW_{id:04}")));
}

#[tokio::test]
async fn history_spills_only_a_placeholder_for_private_packets() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let mut p = Packet::default();
    p.set_packet_name("LOGIN".into());
    p.set_json(r#"{"password":"test-only-secret"}"#.into());
    p.set_body(b"test-only-secret".to_vec());
    add_packet(&mut app, "session-test", p).await;
    app.append(game::PLUGIN_LABEL, 0, test_rows(100))
        .await
        .unwrap();
    input(&mut app, KeyCode::Home).await;
    let OutputItem::Packet(packet) = app.log_viewer.details(0).unwrap().item else {
        panic!()
    };
    assert_eq!(packet.metadata.packet_name, "LOGIN");
    assert!(packet.content.body.is_empty());
    assert!(packet.content.json.contains("Private payload omitted"));
    assert!(!packet.content.json.contains("test-only-secret"));
}

#[tokio::test]
async fn history_replacing_a_search_keeps_only_the_last_filter() {
    let mut app = app().await;
    app.log_viewer.history.settings.memory_mib = 1;
    let label = game::PLUGIN_LABEL;
    app.append(label, 0, test_rows(160)).await.unwrap();
    for target in [42, 501, 502, 584, 505] {
        app.log_viewer.filter(Some((label, target)));
    }
    app.append(label, 1, test_rows(20)).await.unwrap();
    finish_search(&mut app).await;
    assert_eq!(app.log_viewer.history.count(0), 2);
    input(&mut app, KeyCode::Home).await;
    assert_eq!(app.log_viewer.selected(), Some(5));
    input(&mut app, KeyCode::End).await;
    assert_eq!(app.log_viewer.selected(), Some(165));
}
