use super::*;
use serde_json::Value;

async fn decode(opcode: u8, body: Vec<u8>, version: [u8; 4]) -> (Packet, Value) {
    let mut config: Config = toml::from_str(include_str!("../../connection.toml")).unwrap();
    config.game.version = version;
    let mut ctx = CtxMap::default();
    ctx.insert(Arc::new(config));
    ctx.insert(Inspector::default());
    let mut packet = Packet::default();
    packet.set_opcode(PacketOpcode::U8(opcode));
    packet.set_body(body);
    WorldProcessor
        .process(&mut packet, Arc::new(RwLock::new(ctx)))
        .await
        .unwrap();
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
