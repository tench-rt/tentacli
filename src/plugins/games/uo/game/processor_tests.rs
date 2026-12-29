use serde_json::Value;

use super::*;
use crate::plugins::games::uo::opcodes::Opcode;

#[test]
fn server_messages_have_one_route_and_client_only_messages_have_none() {
    let ctx = CtxMap::default();
    let mut game = Processors.get_processors();
    let mut auth = login::Processors.get_processors();
    for &id in Opcode::ALL {
        // IDs shared by both directions (e.g. MOVE_ACK) still have a server route.
        let client_only = matches!(
            id,
            Opcode::CREATE_CHARACTER_OLD
                | Opcode::DISCONNECT
                | Opcode::MOVE_REQUEST
                | Opcode::GOD_MODE_REQUEST
                | Opcode::ATTACK_REQUEST
                | Opcode::DOUBLE_CLICK
                | Opcode::LIFT_ITEM
                | Opcode::DROP_ITEM
                | Opcode::SINGLE_CLICK
                | Opcode::TEXT_COMMAND
                | Opcode::EQUIP_REQUEST
                | Opcode::MOBILE_QUERY
                | Opcode::PLAY_CHARACTER
                | Opcode::RENAME_CHARACTER
                | Opcode::MENU_RESPONSE
                | Opcode::ACCOUNT_LOGIN
                | Opcode::DELETE_CHARACTER
                | Opcode::CREATE_CHARACTER_EC
                | Opcode::GAME_LOGIN
                | Opcode::HELP_REQUEST
                | Opcode::SELL_REPLY
                | Opcode::SELECT_SERVER
                | Opcode::SYSTEM_INFO
                | Opcode::TIP_REQUEST
                | Opcode::TEXT_ENTRY_REPLY
                | Opcode::UNICODE_SPEECH
                | Opcode::GUMP_RESPONSE
                | Opcode::CHAT_COMMAND
                | Opcode::OPEN_CHAT
                | Opcode::OBJECT_HELP_REQUEST
                | Opcode::ACCOUNT_LOGIN_EXTENDED
                | Opcode::CLIENT_METRICS
                | Opcode::BUG_REPORT
                | Opcode::CLIENT_TYPE
                | Opcode::EQUIP_MACRO
                | Opcode::UNEQUIP_MACRO
                | Opcode::LOGIN_SEED
                | Opcode::CRASH_REPORT
                | Opcode::CREATE_CHARACTER
                | Opcode::OPEN_STORE
                | Opcode::PUBLIC_HOUSE_CONTENT
        );
        let count = |processors: &mut Vec<Box<dyn Processor>>| {
            processors
                .iter_mut()
                .map(|p| p.get_handlers(&PacketOpcode::U8(id), &ctx).unwrap().len())
                .sum::<usize>()
        };
        let name = Opcode::get_opcode_name(id).unwrap();
        assert_eq!(count(&mut game), usize::from(!client_only), "game {name}");
        // LOGIN_COMPLETE only marks the game connection as ready.
        assert_eq!(
            count(&mut auth),
            usize::from(!client_only && id != Opcode::LOGIN_COMPLETE),
            "login {name}"
        );
    }
}

#[tokio::test]
async fn version_query_before_relay_is_inspected_without_sending_a_game_reply() {
    let config: Config = toml::from_str(include_str!("../connection.toml")).unwrap();
    let mut ctx = CtxMap::default();
    ctx.insert(Arc::new(config));
    let ctx = Arc::new(RwLock::new(ctx));
    // The same server ID can arrive on either connection. Only the game
    // handshake should answer it, and only once.
    for (processors, replies) in [
        (login::Processors.get_processors(), 0),
        (Processors.get_processors(), 1),
    ] {
        let mut packet = Packet::default();
        packet.set_type(PacketType::Incoming);
        packet.set_opcode(PacketOpcode::U8(Opcode::CLIENT_VERSION));
        packet.set_body(b"7.0.33.1\0".to_vec());
        let mut sent = 0;
        for mut processor in processors {
            let outputs = processor.process(&mut packet, ctx.clone()).await.unwrap();
            for output in outputs.into_iter().flatten() {
                let HandlerOutput::Packets(packets) = output else {
                    panic!("Unexpected side effect while inspecting CLIENT_VERSION");
                };
                sent += packets.len();
            }
        }
        let json: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(json["version"], "7.0.33.1");
        assert_eq!(packet.field_bits("version"), Some(0..72));
        assert_eq!(sent, replies);
    }
}

#[test]
fn unrelated_processors_ignore_each_others_packets() {
    let ctx = CtxMap::default();
    let routes: [(&mut dyn Processor, u8, u8); 5] = [
        (
            &mut movement::MovementProcessor,
            Opcode::MOVE_ACK,
            Opcode::DAMAGE,
        ),
        (
            &mut combat::CombatProcessor,
            Opcode::DAMAGE,
            Opcode::MOBILE_UPDATE,
        ),
        (
            &mut mobile::MobileProcessor,
            Opcode::MOBILE_UPDATE,
            Opcode::WORLD_ITEM,
        ),
        (
            &mut item::ItemProcessor,
            Opcode::WORLD_ITEM,
            Opcode::ASCII_MESSAGE,
        ),
        (
            &mut chat::ChatProcessor,
            Opcode::ASCII_MESSAGE,
            Opcode::MOVE_ACK,
        ),
    ];
    for (processor, own, other) in routes {
        let mut count = |opcode| {
            processor
                .get_handlers(&PacketOpcode::U8(opcode), &ctx)
                .unwrap()
                .len()
        };
        assert_eq!(count(own), 1);
        assert_eq!(count(other), 0);
    }
}

async fn decode(opcode: u8, body: Vec<u8>, version: [u8; 4]) -> (Packet, Value) {
    let mut config: Config = toml::from_str(include_str!("../connection.toml")).unwrap();
    config.game.version = version;
    let mut ctx = CtxMap::default();
    ctx.insert(Arc::new(config));
    ctx.insert(Inspector::default());
    let mut packet = Packet::default();
    packet.set_opcode(PacketOpcode::U8(opcode));
    packet.set_body(body);
    let context = Arc::new(RwLock::new(ctx));
    for mut processor in Processors.get_processors() {
        processor
            .process(&mut packet, context.clone())
            .await
            .unwrap();
    }
    let json = serde_json::from_str(&packet.content.json).unwrap();
    (packet, json)
}

#[tokio::test]
async fn chat_endianness_and_utf16_highlighting() {
    for (opcode, field) in [
        (Opcode::UNICODE_MESSAGE, "text"),
        (Opcode::LOCALIZED_MESSAGE, "arguments"),
    ] {
        let mut body = vec![0; 45];
        body[15..20].copy_from_slice(b"Scout");
        let text = "Привет 🌍";
        for unit in text.encode_utf16().chain([0]) {
            body.extend(if opcode == Opcode::UNICODE_MESSAGE {
                unit.to_be_bytes()
            } else {
                unit.to_le_bytes()
            });
        }
        let (packet, json) = decode(opcode, body, [7, 0, 115, 0]).await;
        assert_eq!(json["name"], "Scout");
        assert_eq!(json[field], text);
        let offsets = packet.metadata.offsets_info;
        assert_eq!(offsets["name"].size, 30);
        assert_eq!(offsets[field].offset, 45);
        assert_eq!(offsets[field].size, 20);
    }
}

#[tokio::test]
async fn zero_skill_id_is_valid_only_for_a_delta() {
    let delta = vec![0xDF, 0, 0, 0, 75, 0, 70, 1, 0x03, 0xE8];
    let (packet, json) = decode(Opcode::SKILLS, delta, [7, 0, 115, 0]).await;
    assert_eq!(json["skills"][0]["id"], 0);
    assert_eq!(json["skills"][0]["skill_name"], "Alchemy");
    assert_eq!(json["skills"][0]["current_value"], 7.5);
    assert_eq!(json["skills"][0]["lock_name"], "Down");
    assert_eq!(json["skills"][0]["cap"], 1000);
    assert_eq!(packet.metadata.offsets_info["skills/0/cap"].offset, 8);

    let list = vec![0, 0, 1, 0, 75, 0, 70, 1, 0, 0];
    let (_, json) = decode(Opcode::SKILLS, list, [7, 0, 115, 0]).await;
    assert_eq!(json["skills"].as_array().unwrap().len(), 1);
    assert_eq!(json["skills"][0]["id"], 1);
    assert_eq!(json["skills"][0]["skill_name"], "Alchemy");
    assert!(json["skills"][0]["cap"].is_null());
}

#[tokio::test]
async fn container_grid_byte_changes_the_parent_offset() {
    for (version, grid) in [([6, 0, 1, 6], None), ([6, 0, 1, 7], Some(9u8))] {
        let mut body = vec![0; 13];
        body.extend(grid);
        body.extend([0x40, 0, 0, 2, 0, 1]);
        let (packet, json) = decode(Opcode::CONTAINER_ITEM, body, version).await;
        assert_eq!(json["item"]["grid_index"], serde_json::json!(grid));
        assert_eq!(json["item"]["container"], 0x4000_0002);
        assert_eq!(
            packet.metadata.offsets_info["item/container"].offset,
            13 + usize::from(grid.is_some())
        );
    }
}
