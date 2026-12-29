#![cfg(feature = "uo")]

#[path = "fixtures/uo.rs"]
mod fixtures;

use fixtures::hex;
use serde_json::{Value, json};
use std::collections::BTreeSet;

use tentacli::client::PacketType::{self, Incoming, Outgoing};
use tentacli::client::{Activity, Packet, ProcessorPlugin};
use tentacli::plugins::games::uo::{config::Config, game::Processors, opcodes::Opcode, protocol};

// External registration lists, deliberately independent of the Rust registry.
// ClassicUO PacketHandlers.Load and ServUO pub57 PacketHandlers.Initialize,
// including the in-game registrations in ServUO's scripts.
const CLASSICUO: &[u8] = &[
    0x03, 0x0B, 0x11, 0x15, 0x16, 0x17, 0x1A, 0x1B, 0x1C, 0x1D, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25,
    0x27, 0x28, 0x29, 0x2C, 0x2D, 0x2E, 0x2F, 0x32, 0x38, 0x3A, 0x3B, 0x3C, 0x4E, 0x4F, 0x53, 0x54,
    0x55, 0x56, 0x5B, 0x65, 0x66, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72, 0x73, 0x74, 0x77, 0x78,
    0x7C, 0x82, 0x85, 0x86, 0x88, 0x89, 0x8C, 0x90, 0x93, 0x95, 0x97, 0x98, 0x99, 0x9A, 0x9E, 0xA1,
    0xA2, 0xA3, 0xA5, 0xA6, 0xA8, 0xA9, 0xAA, 0xAB, 0xAE, 0xAF, 0xB0, 0xB2, 0xB7, 0xB8, 0xB9, 0xBA,
    0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xC1, 0xC2, 0xC4, 0xC6, 0xC7, 0xC8, 0xCA, 0xCB, 0xCC, 0xD0,
    0xD1, 0xD2, 0xD3, 0xD4, 0xD6, 0xD7, 0xD8, 0xDB, 0xDC, 0xDD, 0xDE, 0xDF, 0xE2, 0xE3, 0xE5, 0xE6,
    0xF0, 0xF1, 0xF3, 0xF5, 0xF6, 0xF7, 0xFD,
];
const SERVUO: &[u8] = &[
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x12, 0x13, 0x14, 0x22, 0x2C,
    0x34, 0x3A, 0x3B, 0x47, 0x48, 0x56, 0x58, 0x5D, 0x61, 0x66, 0x6C, 0x6F, 0x71, 0x72, 0x73, 0x75,
    0x79, 0x7D, 0x7E, 0x80, 0x83, 0x8D, 0x91, 0x93, 0x95, 0x96, 0x98, 0x9A, 0x9B, 0x9D, 0x9F, 0xA0,
    0xA4, 0xA7, 0xAD, 0xB1, 0xB3, 0xB5, 0xB6, 0xB8, 0xBB, 0xBD, 0xBE, 0xBF, 0xC2, 0xC8, 0xC9, 0xCA,
    0xCF, 0xD0, 0xD1, 0xD4, 0xD6, 0xD7, 0xD9, 0xDA, 0xE1, 0xEC, 0xED, 0xEF, 0xF0, 0xF4, 0xF8, 0xFA,
    0xFB,
];

fn config() -> Config {
    toml::from_str(include_str!("../src/plugins/games/uo/connection.toml")).unwrap()
}

fn variable(opcode: u8, body: &[u8]) -> Vec<u8> {
    let mut frame = vec![opcode];
    frame.extend(u16::try_from(body.len() + 3).unwrap().to_be_bytes());
    frame.extend(body);
    frame
}

fn activity(packet: &Packet) -> Vec<Activity> {
    let events = Processors.activity_source().unwrap()(packet).events;
    for event in &events {
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert!(
            json.pointer(&format!("/{}", event.path)).is_some(),
            "{}",
            event.path
        );
        assert!(packet.field_bits(&event.path).is_some(), "{}", event.path);
    }
    events
}

#[test]
fn uo_activity_chat_emotes_and_party_messages_only_include_speech() -> anyhow::Result<()> {
    let cfg = config();
    let mut body = hex("00004941 00D9 00 0000 0003");
    body.extend(b"Alder");
    body.resize(41, 0);
    body.extend(b"Woof!\0");
    for (ty, kind) in [(0, "CHAT"), (2, "EMOTE"), (8, "CHAT"), (9, "CHAT")] {
        body[6] = ty;
        let packet = protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?;
        let event = &activity(&packet)[0];
        assert_eq!(event.kind, kind);
        assert!(event.text.contains("Alder · Woof!"));
        assert_eq!(event.objects, [0x4941]);
        assert_eq!(packet.field_bits(&event.path), Some(328..376));
    }
    for ty in [1, 6] {
        body[6] = ty;
        let packet = protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?;
        assert!(activity(&packet).is_empty());
    }
    body[6] = 10;
    let packet = protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?;
    let words = &activity(&packet)[0];
    assert_eq!(words.kind, "SPELL_WORDS");
    assert_eq!(words.text, "Woof! · Alder");
    body[6] = 0;
    body[..4].fill(0xff);
    assert!(activity(&protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?).is_empty());
    let packet = protocol::decode(
        &variable(0xBF, &hex("0006 04 00004941 041F04400000")),
        Incoming,
        &cfg,
    )?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "CHAT");
    assert!(event.text.ends_with("Пр"));
    assert_eq!(event.objects, [0x4941]);
    let packet = protocol::decode(&variable(0x03, &hex("02 0000 0003 486900")), Outgoing, &cfg)?;
    assert_eq!(activity(&packet)[0].kind, "EMOTE");
    for (command, kind) in [(0x25, "CHAT"), (0x26, "EMOTE"), (0x27, "CHAT")] {
        let mut channel = hex("0025 454E5500 0030 00410000 004800690000");
        channel[1] = command;
        let packet = protocol::decode(&variable(0xB2, &channel), Incoming, &cfg)?;
        assert_eq!(activity(&packet)[0].kind, kind);
        assert!(activity(&packet)[0].text.ends_with("A · Hi"));
    }
    for (command, kind) in [(0x61, "CHAT"), (0x65, "CHAT"), (0x7A, "EMOTE")] {
        let mut channel = hex("454E5500 0061 00410000");
        channel[5] = command;
        let packet = protocol::decode(&variable(0xB3, &channel), Outgoing, &cfg)?;
        assert_eq!(activity(&packet)[0].kind, kind);
    }
    for command in [0x41, 0x62, 0x63] {
        let mut channel = hex("454E5500 0061 00410000");
        channel[5] = command;
        let packet = protocol::decode(&variable(0xB3, &channel), Outgoing, &cfg)?;
        assert!(activity(&packet).is_empty());
    }
    Ok(())
}

#[test]
fn uo_activity_craft_and_eating_require_explicit_results() -> anyhow::Result<()> {
    let cfg = config();
    for (id, kind) in [(0x3Au16, "EAT_SOUND"), (0x2D6, "DRINK_SOUND"), (100, "")] {
        let mut frame = hex("54 01 0000 0000 0101 0202 FFFF");
        frame[2..4].copy_from_slice(&id.to_be_bytes());
        let packet = protocol::decode(&frame, Incoming, &cfg)?;
        let events = activity(&packet);
        if kind.is_empty() {
            assert!(events.is_empty());
        } else {
            assert_eq!(events[0].kind, kind);
            assert!(events[0].objects.is_empty());
            assert_eq!(events[0].text, "(257, 514, -1)");
        }
    }
    for (id, kind) in [
        (1044154u32, "CRAFT"),
        (1044157, "CRAFT_FAIL"),
        (500868, "EAT"),
        (500867, ""),
    ] {
        let mut body = hex("FFFFFFFF FFFF 01 0000 0003");
        body.extend(id.to_be_bytes());
        body.resize(47, 0);
        let packet = protocol::decode(&variable(0xC1, &body), Incoming, &cfg)?;
        let events = activity(&packet);
        if kind.is_empty() {
            assert!(events.is_empty());
        } else {
            assert_eq!(events[0].kind, kind);
            assert_eq!(packet.field_bits(&events[0].path), Some(88..120));
        }
    }
    for (layout, kind) in [
        ("{ xmfhtmlgump 0 0 10 10 1044001 0 0 }", "CRAFT_MENU"),
        (
            "{ xmfhtmlgump 0 0 10 10 1044001 0 0 }{ xmfhtmlgumpcolor 0 0 10 10 1044155 0 0 2 }",
            "CRAFT",
        ),
        ("{ xmfhtmltok 0 0 10 10 0 0 2 1044043 @ @ }", "CRAFT_FAIL"),
        ("{ button 0 0 10 10 0 0 1044155 }", "DIALOG"),
    ] {
        let mut body = vec![0; 16];
        body.extend((layout.len() as u16).to_be_bytes());
        body.extend(layout.as_bytes());
        body.extend([0; 2]);
        let packet = protocol::decode(&variable(0xB0, &body), Incoming, &cfg)?;
        assert_eq!(activity(&packet)[0].kind, kind);
    }
    Ok(())
}

#[test]
fn uo_activity_tracks_servuo_combat_damage_and_trade_fields() -> anyhow::Result<()> {
    let cfg = config();
    let frames: Vec<_> = fixtures::server_frames().collect();
    for (class, kind, path, objects) in [
        ("DamagePacket", "DAMAGE", "amount", vec![42]),
        ("DamagePacketOld", "DAMAGE", "amount", vec![42]),
        ("Swing", "SWING", "defender", vec![42]),
        ("ChangeCombatant", "ATTACK_TARGET", "serial", vec![42]),
        ("SetWarMode", "WAR_MODE", "enabled", vec![]),
        ("DeathAnimation", "DEATH", "serial", vec![42, 0x4000_0003]),
        ("BandageTimerPacket", "BANDAGE", "duration_seconds", vec![]),
        ("DisplayBuyListHS", "VENDOR", "serial", vec![42]),
        ("EndVendorBuy", "VENDOR_CLOSE", "vendor", vec![42]),
        ("VendorBuyList", "BUY_LIST", "count", vec![]),
        ("VendorSellList", "SELL_LIST", "vendor", vec![42]),
        ("DisplayGump", "DIALOG", "gump", vec![]),
        ("DisplayGumpPacked", "DIALOG", "gump", vec![]),
        ("DisplayQuestionMenu", "MENU", "question", vec![]),
    ] {
        let frame = frames.iter().find(|f| f.class == class).unwrap();
        let packet = protocol::decode(&frame.raw, Incoming, &cfg)?;
        let events = activity(&packet);
        assert_eq!(events.len(), 1, "{class}");
        let event = &events[0];
        assert_eq!((event.kind, event.path.as_str()), (kind, path), "{class}");
        assert_eq!(event.objects, objects, "{class}");
        if kind == "DAMAGE" {
            let bits = packet.field_bits(path).unwrap();
            assert_eq!(
                bits,
                if class == "DamagePacket" {
                    32..48
                } else {
                    56..64
                }
            );
            assert!(event.text.contains('9'));
        }
    }
    let cleared = protocol::decode(&hex("AA00000000"), Incoming, &cfg)?;
    assert_eq!(activity(&cleared)[0].kind, "ATTACK_STOP");
    assert!(activity(&cleared)[0].objects.is_empty());
    let menu = protocol::decode(&hex("BF000C001400020000002A00"), Incoming, &cfg)?;
    let event = &activity(&menu)[0];
    assert_eq!(event.kind, "CONTEXT_MENU");
    assert_eq!(event.objects, [42]);
    assert_eq!(menu.field_bits(&event.path), Some(32..64));
    Ok(())
}

#[test]
fn uo_activity_distinguishes_classicuo_requests_and_replies() -> anyhow::Result<()> {
    let cfg = config();
    for (method, kind, path) in [
        ("DoubleClick", "INTERACT", "serial"),
        ("AttackRequest", "ATTACK_REQUEST", "serial"),
        ("ChangeWarMode", "WAR_REQUEST", "enabled"),
        ("CastSpell", "CAST_REQUEST", "spell"),
        ("CastSpellFromBook", "CAST_REQUEST", "arguments"),
        ("GumpResponse", "DIALOG_REPLY", "button"),
        ("MenuResponse", "MENU_CHOICE", "index"),
        ("RequestPopupMenu", "MENU_REQUEST", "serial"),
        ("PopupMenuSelection", "MENU_CHOICE", "index"),
        ("BuyRequest", "BUY_REQUEST", "items/0/serial"),
        ("SellRequest", "SELL_REQUEST", "items/0/serial"),
    ] {
        let frame = include_str!("fixtures/uo_classicuo.txt")
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(name, _)| *name == method)
            .unwrap()
            .1;
        let packet = protocol::decode(&hex(frame), Outgoing, &cfg)?;
        let events = activity(&packet);
        assert_eq!(events.len(), 1, "{method}");
        assert_eq!(
            (events[0].kind, events[0].path.as_str()),
            (kind, path),
            "{method}"
        );
    }
    for frame in [
        "0600000000",
        "068000002A",
        "06FFFFFFFF",
        "3B00080000002A00",
        "7301",
    ] {
        let packet = protocol::decode(&hex(frame), Outgoing, &cfg)?;
        assert!(activity(&packet).is_empty(), "{frame}");
    }
    let click = protocol::decode(&hex("0640000003"), Outgoing, &cfg)?;
    let event = &activity(&click)[0];
    assert_eq!(event.kind, "USE_REQUEST");
    assert_eq!(event.objects, [0x4000_0003]);
    assert_eq!(event.object_types.as_ref(), ["Item"]);
    assert_eq!(click.field_bits(&event.path), Some(0..32));
    let use_item = protocol::decode(&hex("BF000D002C400000030000002A"), Outgoing, &cfg)?;
    let event = &activity(&use_item)[0];
    assert_eq!(event.objects, [0x4000_0003, 42]);
    assert_eq!(use_item.field_bits(&event.path), Some(16..48));
    Ok(())
}

#[test]
fn uo_activity_keeps_each_order_line_scoped_to_its_item_and_vendor() -> anyhow::Result<()> {
    let packet = protocol::request(
        Opcode::VENDOR_BUY,
        json!({
            "vendor": 42, "flags": 2, "items": [
                {"layer": 26, "serial": 0x4000_0001, "amount": 2},
                {"layer": 26, "serial": 0x4000_0002, "amount": 5}
            ]
        }),
        &config(),
    )?;
    let events = activity(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].objects, [42, 0x4000_0001]);
    assert_eq!(events[1].objects, [42, 0x4000_0002]);
    assert_eq!(packet.field_bits(&events[0].path), Some(48..80));
    assert_eq!(packet.field_bits(&events[1].path), Some(104..136));
    Ok(())
}

fn check_bits(packet: &Packet, json: &Value) {
    for (path, expected) in &packet.metadata.bit_ranges {
        assert!(packet.metadata.msb_first);
        let bits = packet
            .field_bits(path)
            .unwrap_or_else(|| panic!("Invalid range for {path}"));
        assert_eq!(&bits, expected);
        let field = json
            .pointer(&format!("/{path}"))
            .unwrap_or_else(|| panic!("Unknown path {path}"));
        if !field.is_boolean() && !field.is_u64() {
            continue;
        }
        assert!(bits.len() <= 64);
        let raw = bits.fold(0_u64, |v, bit| {
            v * 2 + u64::from((packet.content.body[bit / 8] >> (7 - bit % 8)) & 1)
        });
        if let Some(flag) = field.as_bool() {
            assert_eq!(flag, raw != 0, "{path}");
        } else if let Some(number) = field.as_u64() {
            let value = if path == "graphic" && json.get("graphic_offset").is_some() {
                (raw >> 8) + (raw & 255)
            } else {
                raw
            };
            assert_eq!(value, number, "{path}");
        }
    }
}

fn check_frame(
    config: &Config,
    direction: PacketType,
    frame: &[u8],
    field: &str,
) -> anyhow::Result<Value> {
    let packet = protocol::decode(frame, direction, config)?;
    let opcode = frame[0];
    let json: Value = serde_json::from_str(&packet.content.json)?;
    check_bits(&packet, &json);
    anyhow::ensure!(
        packet.metadata.packet_size == frame.len(),
        "wrong frame size"
    );
    anyhow::ensure!(packet.metadata.packet_type == direction, "wrong direction");
    if field != "-" {
        anyhow::ensure!(json.get(field).is_some(), "missing field {field}");
    }
    anyhow::ensure!(json.get("trailing").is_none(), "unparsed bytes");
    anyhow::ensure!(json.get("format").is_none(), "unlabeled format field");
    for (name, span) in &packet.metadata.offsets_info {
        anyhow::ensure!(
            span.offset + span.size <= packet.content.body.len(),
            "invalid offset for {name}"
        );
        anyhow::ensure!(
            json.pointer(&format!("/{name}")).is_some(),
            "missing JSON path {name}"
        );
    }
    if direction == Outgoing {
        // Authentication and private chat arguments are hidden before publication.
        if matches!(opcode, 0x80 | 0x91 | 0xCF) || json["arguments"] == "<redacted>" {
            let field = if opcode == 0xB3 {
                "arguments"
            } else {
                "password"
            };
            anyhow::ensure!(json[field] == "<redacted>", "missing redaction");
            let span = &packet.metadata.offsets_info[field];
            anyhow::ensure!(
                packet.content.body[span.offset..span.offset + span.size]
                    .iter()
                    .all(|b| *b == 0),
                "unmasked secret"
            );
        } else {
            let wire = protocol::encode(opcode, &json, config)?;
            anyhow::ensure!(wire == frame, "encode/decode mismatch");
        }
    }
    Ok(json)
}

#[test]
fn uo_layout_markers_keep_their_widths_and_accept_legacy_builder_input() {
    let cfg = config();
    for (direction, frame, field, offset, size) in [
        (Outgoing, hex("35 0001 1234 *648"), "resource_marker", 0, 2),
        (
            Outgoing,
            hex("D9 02 00000001 0000000A *258"),
            "metrics_marker",
            0,
            1,
        ),
        (
            Outgoing,
            variable(0xE1, &hex("0001 00000003")),
            "client_type_marker",
            0,
            2,
        ),
        (
            Incoming,
            variable(0xBF, &hex("001B 0001 40000001 0EFA 0001 0102030405060708")),
            "spellbook_marker",
            2,
            2,
        ),
        (
            Incoming,
            variable(0xD6, &hex("0001 40000001 0000 00000002 00000000")),
            "property_list_marker",
            0,
            2,
        ),
        (
            Incoming,
            variable(0xC3, &hex("00000001 00000002 *14 0001 41 *34")),
            "queue_header",
            0,
            4,
        ),
    ] {
        let packet = protocol::decode(&frame, direction, &cfg).unwrap();
        let mut json: Value = serde_json::from_str(&packet.content.json).unwrap();
        let span = &packet.metadata.offsets_info[field];
        assert_eq!((span.offset, span.size), (offset, size));
        assert_eq!(json[field], if field == "metrics_marker" { 2 } else { 1 });
        if direction == Outgoing {
            let value = json.as_object_mut().unwrap().remove(field).unwrap();
            json["format"] = value;
            assert_eq!(protocol::encode(frame[0], &json, &cfg).unwrap(), frame);
        }
    }
}

#[test]
fn uo_list_terminators_have_their_own_hex_ranges() {
    let cfg = config();
    let shelf = hex(concat!(
        "0001 4000ADFA 0000 018CAAAD 000F9AFE 0000 00105C71 0016 ",
        "3000 0900 3100 3200 3500 0900 3000 0900 3400 3000 3000 00000000"
    ));
    let packet = protocol::decode(&variable(0xD6, &shelf), Incoming, &cfg).unwrap();
    let json: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(json["properties"][1]["arguments"]["max_weight_stones"], 400);
    let span = &packet.metadata.offsets_info["properties/1/arguments/max_weight_stones"];
    assert_eq!((span.offset, span.size), (40, 6));
    let end = &packet.metadata.offsets_info["terminator"];
    assert_eq!((end.offset, end.size), (46, 4));
    assert_eq!(packet.content.body, shelf);

    for (opcode, body, width) in [
        (0x3A, hex("02 0001 0003 0002 01 03E8 0000"), 2),
        (0xD6, hex("0001 40000001 0000 00000002 00000000"), 4),
        (0x78, hex("00000001 *12 40000001 1234 02 0123 00000000"), 4),
        (0x89, hex("40000001 01 40000002 00"), 1),
        (0xF0, hex("02 00 0000002A 00000001 00000000"), 4),
    ] {
        let packet = protocol::decode(&variable(opcode, &body), Incoming, &cfg).unwrap();
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(json["terminator"], 0, "0x{opcode:02X}");
        assert!(json.get("trailing").is_none());
        let span = &packet.metadata.offsets_info["terminator"];
        assert_eq!((span.offset, span.size), (body.len() - width, width));
    }

    // A delta can update skill zero. Character transfers end at the frame boundary.
    for frame in [
        variable(0x3A, &hex("FF 0000 0003 0002 01")),
        variable(0xDB, &hex("000000BB 00000001 *8")),
    ] {
        let packet = protocol::decode(&frame, Incoming, &cfg).unwrap();
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert!(json.get("terminator").is_none());
        assert!(!packet.metadata.offsets_info.contains_key("terminator"));
    }
}

#[test]
fn uo_grid_slots_are_distinct_from_container_coordinates() {
    let mut cfg = config();
    let item = "4001C2F6 1F01 00 0001 0032 006D";
    let parent = "401EAB15 0972";
    let update = hex(&format!("25 {item} 01 {parent}"));
    let contents = variable(
        0x3C,
        &hex(&format!("0002 {item} 00 {parent} {item} FF {parent}")),
    );
    let drop = hex("08 4001C2F6 0032 006D 00 01 401EAB15");
    for (direction, frame, prefix, offset) in [
        (Incoming, &update, "item/", 13),
        (Incoming, &contents, "items/0/", 15),
        (Outgoing, &drop, "", 9),
    ] {
        let fields = check_frame(&cfg, direction, frame, "-").unwrap();
        let packet = protocol::decode(frame, direction, &cfg).unwrap();
        let key = format!("{prefix}grid_index_description");
        assert_eq!(
            fields.pointer(&format!("/{key}")).unwrap(),
            "Enhanced Client container slot (zero-based)"
        );
        let span = &packet.metadata.offsets_info[&key];
        assert_eq!((span.offset, span.size), (offset, 1));
        if frame == &contents {
            assert_eq!(fields["items"][1]["grid_index"], 255);
            assert_eq!(
                fields["items"][1]["grid_index_description"],
                "Unassigned container slot on ServUO"
            );
        }
    }
    cfg.game.version = [6, 0, 1, 6];
    let legacy = hex(&format!("25 {item} {parent}"));
    let fields = check_frame(&cfg, Incoming, &legacy, "item").unwrap();
    assert!(fields["item"].get("grid_index_description").is_none());
}

#[test]
fn uo_font_labels_use_the_message_encoding_and_original_two_bytes() {
    let cfg = config();
    let ascii = "ASCII font 3 (fonts.mul)";
    let unicode = "Unicode font (unifont3.mul)";
    for (direction, opcode, body, expected) in [
        (
            Incoming,
            0xCC,
            "FFFFFFFF FFFF 06 03B2 0003 000F61D9 03 *30 4B656570657200 0000",
            unicode,
        ),
        (Incoming, 0xC1, "*9 0003 00112233 *30 0000", unicode),
        (
            Incoming,
            0xAE,
            "*9 0000 454E5500 *30 0000",
            "Unicode font (unifont.mul)",
        ),
        (Incoming, 0x1C, "*9 0003 *30 00", ascii),
        (Outgoing, 0x03, "00 0035 0003 486900", ascii),
        (
            Outgoing,
            0xAD,
            "00 0035 0003 454E5500 004800690000",
            unicode,
        ),
    ] {
        let frame = variable(opcode, &hex(body));
        let fields = check_frame(&cfg, direction, &frame, "font").unwrap();
        assert_eq!(fields["font_name"], expected);
        let packet = protocol::decode(&frame, direction, &cfg).unwrap();
        let span = &packet.metadata.offsets_info["font_name"];
        assert_eq!(span.offset, if direction == Incoming { 9 } else { 3 });
        assert_eq!(span.size, 2);
    }
    let unknown = variable(0x1C, &hex("*9 FFFF *30 00"));
    let fields = check_frame(&cfg, Incoming, &unknown, "font").unwrap();
    assert_eq!(fields["font"], 65535);
    assert!(fields.get("font_name").is_none());
}

#[test]
fn uo_buff_icon_labels_use_their_own_wire_ids_even_on_removal() {
    let cfg = config();
    let removed = variable(0xDF, &hex("00000001 045F 0000 00000000"));
    let packet = protocol::decode(&removed, Incoming, &cfg).unwrap();
    let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(fields["icon"], 1119);
    assert_eq!(fields["icon_name"], "Heat of Battle");
    assert!(fields.get("effects").is_none());
    let span = &packet.metadata.offsets_info["icon_name"];
    assert_eq!((span.offset, span.size), (4, 2));
    assert_eq!(packet.content.body, removed[3..]);

    let frame = variable(0xDF, &hex("00000001 045F 0002 *4 03ED *29 *4 040E *29"));
    let packet = protocol::decode(&frame, Incoming, &cfg).unwrap();
    let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
    for (path, id, label, offset) in [
        ("icon", 1119, "Heat of Battle", 4),
        ("effects/0/icon", 1005, "Night Sight", 12),
        ("effects/1/icon", 1038, "Poison", 47),
    ] {
        assert_eq!(fields.pointer(&format!("/{path}")).unwrap(), id);
        assert_eq!(fields.pointer(&format!("/{path}_name")).unwrap(), label);
        for key in [path.to_string(), format!("{path}_name")] {
            let span = &packet.metadata.offsets_info[&key];
            assert_eq!((span.offset, span.size), (offset, 2));
        }
    }

    for icon in [0u16, 1003, 1061, 1125, u16::MAX] {
        let mut frame = removed.clone();
        frame[7..9].copy_from_slice(&icon.to_be_bytes());
        let fields = check_frame(&cfg, Incoming, &frame, "icon").unwrap();
        assert_eq!(fields["icon"], icon);
        assert!(fields.get("icon_name").is_none());
    }
}

#[test]
fn uo_time_fields_use_packet_specific_units_and_keep_the_wire_width() {
    let cfg = config();
    for (frame, key, value, offset, size) in [
        (
            hex("6E 00000001 0010 0003 0001 000002"),
            "classicuo_frame_interval_ms",
            320,
            12,
            1,
        ),
        (hex("FD 03"), "minimum_seconds", 20, 0, 1),
        (hex("FD 03"), "maximum_seconds", 30, 0, 1),
        (
            variable(0xBF, &hex("0031 0001 00000E21 00000004")),
            "duration_seconds",
            4,
            8,
            4,
        ),
        (
            variable(
                0xDF,
                &hex(
                    "00000001 03EA 0001 00000000 03EA 0001 00000000 003C *3 00112233 00112234 *10",
                ),
            ),
            "effects/0/duration_seconds",
            60,
            20,
            2,
        ),
        (hex("C9 01 000003E8"), "ticks_ms", 1000, 1, 4),
        (
            hex("F2 *8 00000000000003E8 *8"),
            "server_receive_time_ms",
            1000,
            8,
            8,
        ),
    ] {
        let packet = protocol::decode(&frame, Incoming, &cfg).unwrap();
        let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(fields.pointer(&format!("/{key}")).unwrap(), value);
        let span = &packet.metadata.offsets_info[key];
        assert_eq!((span.offset, span.size), (offset, size), "{key}");
    }
    let legacy = json!({"sequence": 1, "ticks": 1000});
    assert_eq!(
        protocol::encode(0xCA, &legacy, &cfg).unwrap(),
        hex("CA 01 000003E8")
    );
}

#[test]
fn uo_status_modifiers_are_signed_words_in_classic_and_enhanced_order() {
    let cfg = config();
    let mut body = hex("00028FA0 4173686775617264 *22 0049 0049 00 06 *48");
    let decode = |body: &[u8]| {
        let packet = protocol::decode(&variable(0x11, body), Incoming, &cfg).unwrap();
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        (json, packet.metadata.offsets_info)
    };
    let base = body.len();
    body.extend(hex("0046 0046 0046 0046 0046 0000 002D *14 FFFE"));
    let (json, spans) = decode(&body);
    let modifiers = &json["modifiers"];
    assert_eq!(modifiers.as_object().unwrap().len(), 15);
    assert_eq!(modifiers["max_physical_resistance"], 70);
    assert_eq!(modifiers["max_energy_resistance"], 70);
    assert_eq!(modifiers["max_defense_chance_increase"], 45);
    assert_eq!(modifiers["lower_mana_cost"], -2);
    assert!(json.get("extra_modifiers").is_none());
    for (index, key) in modifiers.as_object().unwrap().keys().enumerate() {
        let span = &spans[&format!("modifiers/{key}")];
        assert_eq!((span.offset, span.size), (base + index * 2, 2));
    }
    body.extend(hex("0001 *24 0009 1234"));
    let (json, spans) = decode(&body);
    assert_eq!(json["modifiers"]["enhanced"]["hits_regen"], 1);
    assert_eq!(json["modifiers"]["enhanced"]["bonus_mana"], 9);
    assert_eq!(spans["modifiers/enhanced/bonus_mana"].offset, base + 56);
    assert_eq!(json["extra_modifiers"], json!([0x1234]));
    assert_eq!(spans["extra_modifiers/0"].offset, base + 58);
    let (short, _) = decode(&body[..base + 4]);
    assert!(short.get("modifiers").is_none());
    assert_eq!(short["extra_modifiers"], json!([70, 70]));
}

#[test]
fn uo_all_registered_opcodes_have_packet_fixtures() {
    let config = config();
    let mut incoming = BTreeSet::new();
    let mut outgoing = BTreeSet::new();
    let mut errors = Vec::new();
    for line in include_str!("fixtures/uo_packets.txt").lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut columns = line.splitn(5, ' ');
        let direction = columns.next().unwrap();
        let id = u8::from_str_radix(columns.next().unwrap(), 16).unwrap();
        let header = columns.next().unwrap();
        let field = columns.next().unwrap();
        let body = hex(columns.next().unwrap_or_default());
        let frame = match header {
            "F" => [vec![id], body].concat(),
            "V" => variable(id, &body),
            _ => panic!("Unknown fixture framing: {header}"),
        };
        for (kind, marker, ids) in [
            (Incoming, "S", &mut incoming),
            (Outgoing, "C", &mut outgoing),
        ] {
            if direction == marker || direction == "B" {
                ids.insert(id);
                if let Err(error) = check_frame(&config, kind, &frame, field) {
                    errors.push(format!("{marker} 0x{id:02X}: {error:#}"));
                }
            }
        }
    }
    for id in CLASSICUO {
        assert!(incoming.contains(id), "No server packet 0x{id:02X}");
    }
    for id in SERVUO {
        assert!(outgoing.contains(id), "No client packet 0x{id:02X}");
    }
    for id in Opcode::ALL {
        assert!(
            incoming.contains(id) || outgoing.contains(id),
            "Missing packet 0x{id:02X}"
        );
        assert!(Opcode::get_opcode_name(*id).is_some());
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn uo_servuo_reference_frames() {
    let config = config();
    for fixture in fixtures::server_frames() {
        let fixtures::ServerFrame {
            class,
            raw: frame,
            compressed,
            path,
            expected,
        } = fixture;
        assert!(!compressed.is_empty(), "{class}: empty Huffman block");
        let packet = protocol::decode(&frame, Incoming, &config)
            .unwrap_or_else(|e| panic!("{class}: {e:#}"));
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        check_bits(&packet, &json);
        assert_eq!(
            u8::try_from(&packet.metadata.opcode).unwrap(),
            frame[0],
            "{class}"
        );
        assert!(
            json.get("opcode").is_none(),
            "{class}: duplicate header opcode"
        );
        assert_eq!(json.pointer(path), Some(&expected), "{class} {path}");
        assert!(json.get("trailing").is_none(), "{class}: unexpected bytes");
        assert_eq!(packet.metadata.packet_size, frame.len());
        let bytes = |name: &str| {
            let span = &packet.metadata.offsets_info[name];
            &packet.content.body[span.offset..span.offset + span.size]
        };
        if class == "DisplayGumpPacked" {
            assert!(packet.metadata.decompressed);
            let layout = format!("{}\0", json["layout"].as_str().unwrap());
            assert_eq!(bytes("layout"), layout.as_bytes());
            let count = json["lines"].as_array().unwrap().len() as u32;
            assert_eq!(bytes("line_count"), count.to_be_bytes());
            if count > 0 {
                assert_eq!(bytes("lines/0"), hex("041F04400438043204350442"));
                assert_eq!(bytes("lines/1"), hex("0054006500730074"));
            }
        }
        if class == "DesignStateDetailed" {
            assert!(packet.metadata.decompressed);
            assert_eq!(json["planes"][0]["tiles"][10], 0x791);
            assert_eq!(bytes("planes/0/tiles/10"), [0x07, 0x91]);
            assert_eq!(bytes("planes/1/plane"), [0x09]);
            assert_eq!(bytes("planes/1/tiles/0/graphic"), [0x09, 0x99]);
            assert_eq!(bytes("planes/1/tiles/0/z"), [3]);
        }
    }
}

#[test]
fn uo_client_packet_builders_infer_lengths_and_reject_bad_fields() {
    let cfg = config();
    let command = json!({"direction": 0x87, "sequence": 42, "fast_walk_key": 0x12345678});
    assert_eq!(
        protocol::encode(Opcode::MOVE_REQUEST, command, &cfg).unwrap(),
        hex("02 87 2A 12345678")
    );
    let request = json!({"serial": 42, "gump": 25, "button": 7,
        "switches":[{"id": 2}], "entries":[{"id": 3,"text":"Я🌍"}]});
    let frame = protocol::encode(Opcode::GUMP_RESPONSE, &request, &cfg).unwrap();
    assert_eq!(
        frame,
        hex(
            "B1 0025 0000002A 00000019 00000007 00000001 00000002 00000001 0003 0003 042F D83C DF0D"
        )
    );
    let mut invalid = request;
    invalid["entry_count"] = json!(2);
    assert!(protocol::encode(Opcode::GUMP_RESPONSE, invalid, &cfg).is_err());
    for input in [
        json!({"sequence":256}),
        json!({}),
        json!({"sequence":1,"extra":2}),
    ] {
        assert!(protocol::encode(Opcode::PING, input, &cfg).is_err());
    }
}

#[test]
fn uo_classicuo_reference_frames() {
    let modern = config();
    let mut legacy = config();
    legacy.game.version = [5, 0, 0, 0];
    let mut errors = Vec::new();
    for line in include_str!("fixtures/uo_classicuo.txt").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let (method, bytes) = line.split_once(' ').unwrap();
        let frame = hex(bytes);
        let cfg = match method {
            "DropRequest_Old" | "SpellLegacy" => &legacy,
            _ => &modern,
        };
        if let Err(error) = check_frame(cfg, Outgoing, &frame, "-") {
            errors.push(format!("{method} (0x{:02X}): {error:#}", frame[0]));
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn uo_subcommands_by_direction() {
    let cfg = config();
    for line in include_str!("fixtures/uo_commands.txt").lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let mut columns = line.splitn(4, ' ');
        let direction = match columns.next().unwrap() {
            "S" => Incoming,
            "C" => Outgoing,
            _ => panic!("{line}"),
        };
        let opcode = u8::from_str_radix(columns.next().unwrap(), 16).unwrap();
        let name = columns.next().unwrap();
        let body = hex(columns.next().unwrap());
        let key = if opcode == Opcode::KRRIOS {
            "action_name"
        } else {
            "command_name"
        };
        let packet = check_frame(&cfg, direction, &variable(opcode, &body), key)
            .unwrap_or_else(|e| panic!("{line}: {e:#}"));
        assert_eq!(packet[key], name, "{line}");
    }
}

#[test]
fn uo_all_256_packet_ids_have_framing_or_a_layout() {
    // IDs with no registered game packet in either reference implementation.
    // ClassicUO still has a length for each one. Zero means variable size.
    let reserved: &[(u8, usize)] = &[
        (0x8F, 0),
        (0xCD, 1),
        (0xCE, 0),
        (0xD5, 9),
        (0xE4, 0),
        (0xE7, 12),
        (0xE8, 13),
        (0xE9, 75),
        (0xEA, 3),
        (0xEB, 0),
        (0xEE, 10),
        (0xF9, 0),
        (0xFF, 0),
    ];
    let mut ids = Opcode::ALL.iter().copied().collect::<BTreeSet<_>>();
    let mut cfg = config();
    for &(id, size) in reserved {
        assert!(ids.insert(id), "Already named 0x{id:02X}");
        let bytes = if size == 0 {
            variable(id, &[3, 2, 1])
        } else {
            [vec![id], vec![0xAA; size - 1]].concat()
        };
        for direction in [Incoming, Outgoing] {
            let frame = protocol::decode(&bytes, direction, &cfg).unwrap();
            assert_eq!(frame.metadata.packet_name, format!("UNKNOWN_0x{id:02X}"));
            assert_eq!(frame.metadata.packet_size, bytes.len());
            assert_eq!(frame.content.body, bytes[if size == 0 { 3 } else { 1 }..]);
        }
    }
    assert_eq!(ids.len(), 256);
    cfg.packet_lengths.insert(0xFF, 3);
    let custom = protocol::decode(&[0xFF, 3, 7], Incoming, &cfg).unwrap();
    assert_eq!(custom.content.body, [3, 7]);

    for id in [Opcode::EXTENDED_COMMAND, Opcode::ENCODED_COMMAND] {
        let mut data = if id == Opcode::ENCODED_COMMAND {
            vec![0; 4]
        } else {
            vec![]
        };
        data.extend([0xCA, 0xFE, 1, 2, 3]);
        let frame = variable(id, &data);
        for direction in [Incoming, Outgoing] {
            let json = check_frame(&cfg, direction, &frame, "command").unwrap();
            assert_eq!(json["command_name"], "UNKNOWN");
            assert_eq!(json["arguments"], json!([1, 2, 3]));
        }
    }
}

#[test]
fn uo_versions_and_conditional_fields() {
    let mut cfg = config();
    let raw = variable(
        Opcode::WORLD_ITEM,
        &hex("C000002A 8034 02 000C 8010 C020 07 FD 0123 01"),
    );
    let item = check_frame(&cfg, Incoming, &raw, "serial").unwrap();
    assert_eq!(item["serial"], 0x4000002A);
    assert_eq!(item["graphic"], 0x36);
    assert_eq!(item["amount"], 12);
    assert_eq!(item["x"], 16);
    assert_eq!(item["y"], 32);
    assert_eq!(item["light"], 7);
    assert_eq!(item["z"], -3);
    assert_eq!(item["hue"], 0x123);
    assert_eq!(item["flags"], "0x01: UNKNOWN_0x1");
    let pet = protocol::decode(&hex("31 0008 00000001 00"), Incoming, &cfg).unwrap();
    assert_eq!(pet.metadata.packet_name, "PET_WINDOW");
    let ack = protocol::decode(&hex("22 0000"), Outgoing, &cfg).unwrap();
    assert_eq!(ack.metadata.packet_name, "RESYNCHRONIZE");

    cfg.game.version = [6, 0, 1, 6];
    let mobile = variable(
        Opcode::MOBILE_INCOMING,
        &hex("00000001 *12 40000001 9234 02 0123 40000002 0234 04 00000000"),
    );
    let fields = check_frame(&cfg, Incoming, &mobile, "equipment").unwrap();
    assert_eq!(fields["equipment"][0]["graphic"], 0x1234);
    assert_eq!(fields["equipment"][0]["hue"], 0x123);
    assert_eq!(fields["equipment"][1]["graphic"], 0x234);
    assert!(fields["equipment"][1].get("hue").is_none());
    let update = hex("25 40000002 1234 00 0001 0002 0003 40000001 0004");
    let fields = check_frame(&cfg, Incoming, &update, "item").unwrap();
    assert_eq!(fields["item"]["container"], 0x40000001);
    assert!(fields["item"]["grid_index"].is_null());
    let old = hex("F3 0001 00 40000002 1234 *14");
    check_frame(&cfg, Incoming, &old, "graphic").unwrap();
    check_frame(&cfg, Incoming, &hex("BA 01 0001 0002"), "active").unwrap();
    check_frame(&cfg, Incoming, &hex("99 01 00000001 *12 1234 *6"), "multi").unwrap();
    cfg.game.version = [5, 0, 0, 0];
    check_frame(&cfg, Outgoing, &hex("E1 0009 0001 00000003"), "client_type").unwrap();
    let old = protocol::decode(&[0x31], Incoming, &cfg).unwrap();
    assert_eq!(old.metadata.packet_name, "ATTACK_ENDED");
    assert!(protocol::decode(&[0x16], Incoming, &cfg).is_ok());
}

#[test]
fn uo_packed_fields_select_only_their_own_bits() {
    let cfg = config();
    for (direction, frame, start) in [
        (Outgoing, hex("02 87 2A 12345678"), 0),
        (Incoming, hex("77 00000001 *7 87 *4"), 88),
    ] {
        let packet = protocol::decode(&frame, direction, &cfg).unwrap();
        assert_eq!(packet.field_bits("running"), Some(start..start + 1));
        assert_eq!(packet.field_bits("direction"), Some(start + 5..start + 8));
    }
    let locks = variable(0xBF, &hex("0019 02 00000001 00 16"));
    let packet = protocol::decode(&locks, Incoming, &cfg).unwrap();
    assert_eq!(packet.field_bits("strength_lock"), Some(66..68));
    assert_eq!(packet.field_bits("dexterity_lock"), Some(68..70));
    assert_eq!(packet.field_bits("intelligence_lock"), Some(70..72));
}

#[test]
fn uo_keyword_speech_and_redaction() {
    let cfg = config();
    for (keywords, packed) in [
        (vec![], "0000"),
        (vec![0x123], "001123"),
        (vec![0x123, 0x456], "0021234560"),
        (vec![0x123, 0x456, 0x789], "003123456789"),
    ] {
        let body = hex(&format!("C0 002C 0003 454E5500 {packed} D09CD0B8D18000"));
        let fields = check_frame(
            &cfg,
            Outgoing,
            &variable(Opcode::UNICODE_SPEECH, &body),
            "keywords",
        )
        .unwrap();
        assert_eq!(fields["keywords"], json!(keywords));
        let packet =
            protocol::decode(&variable(Opcode::UNICODE_SPEECH, &body), Outgoing, &cfg).unwrap();
        assert_eq!(packet.field_bits("keyword_count"), Some(72..84));
        assert_eq!(
            packet.field_bits("keywords"),
            (!keywords.is_empty()).then_some(84..84 + 12 * keywords.len())
        );
        for i in 0..keywords.len() {
            let start = 9 * 8 + (i + 1) * 12;
            assert_eq!(
                packet.field_bits(&format!("keywords/{i}")),
                Some(start..start + 12)
            );
        }
        assert_eq!(fields["text"], "Мир");
    }
    let body = hex("0000002A 54657374 *26 73616D706C65 *24");
    let login = protocol::decode(&[vec![0x91], body].concat(), Outgoing, &cfg).unwrap();
    assert_eq!(&login.content.body[..4], &[0; 4]);
    assert_eq!(&login.content.body[34..], &[0; 30]);
    assert!(!login.content.json.contains("sample"));
    let command = json!({"language":"ENU","command":0x62, "arguments":"example"});
    assert!(protocol::request(Opcode::CHAT_COMMAND, command, &cfg).is_err());
    let list = variable(
        Opcode::CHARACTER_LIST,
        &hex("01 53636F7574 *25 73616D706C65 *24 00"),
    );
    let accounts = protocol::decode(&list, Incoming, &cfg).unwrap();
    assert_eq!(&accounts.content.body[31..61], &[0; 30]);
    assert!(!accounts.content.json.contains("sample"));
}

#[test]
fn uo_rejects_bad_lengths_counts_and_compressed_blocks() {
    let cfg = config();
    for (direction, frame) in [
        (Incoming, vec![]),
        (Incoming, hex("55 73 00")),
        (Incoming, hex("BF 0002")),
        (Incoming, hex("BF 0006 0008")),
        (Incoming, variable(0xBF, &hex("0018 FFFFFFFF"))),
        (
            Incoming,
            variable(0xD6, &hex("0001 40000001 0000 00000002 000000")),
        ),
        (
            Incoming,
            variable(0xD6, &hex("0001 40000001 0000 00000002 00112233 0004 01")),
        ),
        (
            Incoming,
            variable(0xD8, &hex("03 00 40000001 00000002 0001 0001 02")),
        ),
        (Incoming, variable(0xDD, &hex("*16 00000004 FFFFFFFF"))),
        (Incoming, variable(0xF7, &hex("0001 77 *16"))),
        (Outgoing, variable(0xB1, &hex("*12 FFFFFFFF"))),
        (Outgoing, variable(0xAD, &hex("C0 *8 FFF0"))),
        (Outgoing, variable(0xAC, &hex("*7 0002 4142"))),
    ] {
        assert!(
            protocol::decode(&frame, direction, &cfg).is_err(),
            "{frame:02X?}"
        );
    }
    let mut gump = fixtures::server_frames()
        .find(|f| f.class == "DisplayGumpPacked")
        .unwrap()
        .raw;
    let size = u32::from_be_bytes(gump[19..23].try_into().unwrap());
    // Drop the checksum, adjusting both lengths so only zlib can detect it.
    gump.drain(23 + size as usize - 4..23 + size as usize);
    gump[19..23].copy_from_slice(&(size - 4).to_be_bytes());
    let len = gump.len() as u16;
    gump[1..3].copy_from_slice(&len.to_be_bytes());
    assert!(protocol::decode(&gump, Incoming, &cfg).is_err());
    let bad_text = json!({"mode":1,"serial":42,"command":1,"text":"abc","text_length":5});
    assert!(protocol::encode(Opcode::CHARACTER_PROFILE, bad_text, &cfg).is_err());
}

#[test]
fn uo_activity_names_spells_in_books_macros_targets_and_spoken_words() -> anyhow::Result<()> {
    let cfg = config();
    for (frame, name, id) in [
        ("BF0009001C00020007", "Reactive Armor", 7),
        ("120009273720343200", "Reactive Armor", 7),
        ("12000756343000", "Summon Creature", 40),
        ("BF000B002D006500004941", "Animate Dead", 101),
    ] {
        let bytes = hex(frame);
        let packet = protocol::decode(&bytes, Outgoing, &cfg)?;
        let data: Value = serde_json::from_str(&packet.content.json)?;
        assert_eq!(data["spell"], id);
        assert_eq!(data["spell_name"], name);
        assert_eq!(packet.field_bits("spell_name"), packet.field_bits("spell"));
        let ev = &activity(&packet)[0];
        assert_eq!(ev.kind, "CAST_REQUEST");
        assert!(ev.text.starts_with(&format!("{name} #{id}")));
        assert_eq!(protocol::encode(bytes[0], &data, &cfg)?, bytes);
    }
    let scroll = variable(0x12, b"/1073741826 42\0");
    let packet = protocol::decode(&scroll, Outgoing, &cfg)?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert!(data.get("spell_name").is_none());
    assert_eq!(activity(&packet)[0].objects, [0x40000002, 42]);
    assert_eq!(protocol::encode(scroll[0], &data, &cfg)?, scroll);
    let unknown = protocol::decode(&hex("BF0009001C0002FFFF"), Outgoing, &cfg)?;
    assert_eq!(activity(&unknown)[0].text, "Spell #65535");

    let mut body = hex("00004941 00D9 0A 0000 0003");
    body.extend(b"Alder");
    body.resize(41, 0);
    body.extend(b"in POR ylem\0");
    let packet = protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?;
    let ev = &activity(&packet)[0];
    assert_eq!((ev.kind, ev.path.as_str()), ("SPELL_WORDS", "text"));
    assert_eq!(ev.text, "Magic Arrow #5 · Alder");
    assert_eq!(ev.objects, [0x4941]);
    assert!(packet.field_bits("spell").is_none());
    body[6] = 0;
    let chat = protocol::decode(&variable(0x1C, &body), Incoming, &cfg)?;
    assert_eq!(activity(&chat)[0].kind, "CHAT");
    Ok(())
}
