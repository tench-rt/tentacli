use super::fixtures::*;
use super::opcodes::{Create, Method, Opcode};
use super::*;
use anyhow::Result;
use serde_json::{Value, json};

async fn decode(context: &SharedContext, mut wire: Vec<u8>) -> Result<Packet> {
    let mut packet = PacketReader.read(&mut wire, &*context.read().await)?;
    for mut processor in Processors.get_processors() {
        processor.process(&mut packet, context.clone()).await?;
    }
    for path in packet.metadata.offsets_info.keys() {
        assert!(
            packet.field_bits(path).is_some(),
            "Invalid range for {path}"
        );
    }
    Ok(packet)
}

fn row(packet: &Packet) -> Value {
    serde_json::from_str(&packet.content.json).unwrap()
}

fn activity(packet: &Packet) -> Vec<Activity> {
    Processors.activity_source().unwrap()(packet).events
}

#[tokio::test]
async fn windward_spectator_switch_keeps_the_player_and_points_to_the_boolean() -> Result<()> {
    let ctx = SharedContext::default();
    let joined = decode(&ctx, player(21, "Reef")).await?;
    let id = row(&joined)["object_id"].as_u64().unwrap();
    let source = Processors.object_source().unwrap();
    for enabled in [true, false, true] {
        let packet = decode(&ctx, spectator(21, enabled)).await?;
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["name"], "Reef");
        assert_eq!(card["observer"], enabled);
        let event = activity(&packet).remove(0);
        assert_eq!(event.kind, "SPECTATOR");
        assert_eq!(event.objects, [id]);
        assert_eq!(event.path, "data/children/0/value");
        let flag = packet.content.body.len() - 2;
        assert_eq!(
            packet.field_bits(&event.path),
            Some(flag * 8..(flag + 1) * 8)
        );
        assert_eq!(packet.content.body[flag], u8::from(enabled));
        let repeat = decode(&ctx, spectator(21, enabled)).await?;
        assert_eq!(activity(&repeat)[0].kind, "PROFILE");
    }
    // A replacement with no flag also clears the previous observer bit.
    let mut body = 21i32.to_le_bytes().to_vec();
    body.push(0);
    let reset = decode(&ctx, frame(Opcode::SYNC_PLAYER_DATA, &body)).await?;
    assert_eq!(row(&reset)["observer"], false);
    assert_eq!(activity(&reset)[0].path, "data");
    assert_eq!(reset.field_bits("data"), Some(32..40));
    Ok(())
}

#[tokio::test]
async fn windward_region_and_player_totals_keep_nested_offsets_and_identity() -> Result<()> {
    let ctx = SharedContext::default();
    let zone = decode(&ctx, roster(1075)).await?;
    let mut region = remote(1, Method::REGION, 2);
    region.push(253);
    text(&mut region, "ZoneData");
    let cell_start = region.len();
    region.push(255); // Compact Int32 ID, then one-byte grid coordinates.
    region.extend(1075i32.to_le_bytes());
    region.extend([19, 32]);
    region.extend([0u8; 8]);
    region.extend([255u8; 8]); // Default challenge level.
    region.push(0);
    region.extend(0f32.to_le_bytes());
    region.push(4);
    region.extend(2i32.to_le_bytes());
    let packet = decode(&ctx, frame(Opcode::FORWARD_TO_OTHERS_SAVED, &region)).await?;
    assert_eq!(row(&packet)["name"], "Zone (19, 32) #1075");
    assert_eq!(row(&packet)["initial_level"], 13);
    assert_eq!(row(&packet)["object_id"], row(&zone)["object_id"]);
    assert_eq!(
        packet.field_bits(&activity(&packet)[0].path),
        Some(cell_start * 8..(cell_start + 5) * 8)
    );
    let joined = decode(&ctx, player(8, "Wave")).await?;
    let prefab = creation(901, 8, "Prefabs/Player", Create::PREFAB, 0);
    decode(&ctx, frame(Opcode::RESPONSE_CREATE, &prefab)).await?;
    let mut summary = remote(901, Method::SUMMARY, 7);
    for value in [125i32, 76, 3, 2, 4, 0, 9] {
        summary.push(4);
        summary.extend(value.to_le_bytes());
    }
    for _ in 0..2 {
        let report = decode(&ctx, frame(Opcode::FORWARD_TO_OTHERS, &summary)).await?;
        assert_eq!(row(&report)["object_id"], row(&joined)["object_id"]);
        assert_eq!(activity(&report)[0].path, "total_damage");
    }
    let id = row(&joined)["object_id"].as_u64().unwrap();
    let source = Processors.object_source().unwrap();
    let card = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(card["captures"], 3);
    assert_eq!(card["name"], "Wave");
    Ok(())
}

#[tokio::test]
async fn windward_partial_stream_refines_a_unit_without_changing_its_id() -> Result<()> {
    let ctx = SharedContext::default();
    let unit = decode(&ctx, health(5, 1.)).await?;
    for x in [16., 32.] {
        let ship = decode(&ctx, movement(5, x, true)).await?;
        assert_eq!(row(&ship)["kind"], "Ship");
        assert_eq!(row(&ship)["name"], format!("Ship ({x:.1}, 24.0) #5"));
        assert_eq!(row(&ship)["object_id"], row(&unit)["object_id"]);
    }
    Ok(())
}

#[tokio::test]
async fn windward_spectator_profile_and_directory() -> Result<()> {
    let config = ConfigParser::parse_from_string(include_str!("connection.toml").into())?;
    let network = WindwardPlugin::new(config)?;
    let context = SharedContext::default();
    let (queue, _) = tokio::sync::mpsc::channel(1);
    let cancel = CancellationToken::new();
    let (tx, _) = async_broadcast::broadcast(4);
    network
        .on_connect(queue, tx, &cancel, context.clone())
        .await?;
    let mut builder = network.get_builders().pop().unwrap();
    let outputs = builder.build(context.clone()).await?;
    let [HandlerOutput::Packets(login)] = outputs.as_slice() else {
        panic!("missing login")
    };
    let mut expected = Vec::new();
    profile(&mut expected, 12, "Tentacli", true); // First word is protocol 12 in REQUEST_ID.
    assert_eq!(
        PacketSerializer.serialize(&login[0], &CtxMap::new())?,
        frame(Opcode::REQUEST_ID, &expected)
    );
    assert_eq!(row(&login[0])["player"]["observer"], 1);
    let mut response = 12i32.to_le_bytes().to_vec();
    response.extend(9i32.to_le_bytes());
    response.extend(1000i64.to_le_bytes());
    let mut wire = frame(Opcode::RESPONSE_ID, &response);
    let mut packet = PacketReader.read(&mut wire, &CtxMap::new())?;
    let mut processor = connection::ConnectionProcessor;
    let outputs = processor
        .process(&mut packet, context.clone())
        .await?
        .unwrap();
    let [HandlerOutput::Packets(requests)] = outputs.as_slice() else {
        panic!("missing directory request")
    };
    assert_eq!(
        requests
            .iter()
            .map(|p| u8::try_from(&p.metadata.opcode).unwrap())
            .collect::<Vec<_>>(),
        [Opcode::REQUEST_SET_ALIAS, Opcode::REQUEST_CHANNEL_LIST]
    );
    assert!(!(network.session_profile().unwrap().allowed)(&requests[0]));
    assert!(activity(&packet).is_empty());
    assert!(activity(&decode(&context, frame(Opcode::RESPONSE_PING, &[])).await?).is_empty());
    cancel.cancel();
    Ok(())
}

#[tokio::test]
async fn windward_roster_keeps_data_nodes_and_byte_offsets_separate() -> Result<()> {
    let ctx = SharedContext::default();
    let mut body = 1075i32.to_le_bytes().to_vec();
    body.extend(2i16.to_le_bytes());
    profile(&mut body, 6, "Ира", true);
    let offset = body.len() + 4;
    profile(&mut body, 7, "Tess", false);
    let packet = decode(&ctx, frame(Opcode::RESPONSE_JOINING_CHANNEL, &body)).await?;
    let roster = row(&packet);
    assert_eq!(roster["players"][0]["observer"], true);
    assert_eq!(roster["players"][1]["observer"], false);
    assert_eq!(
        packet.field_bits("players/1/nickname"),
        Some(offset * 8..(offset + 5) * 8)
    );
    let events = activity(&packet);
    assert_eq!(events.len(), 3);
    assert_eq!(events[2].path, "players/1/nickname");
    assert_eq!(events[1].objects.len(), 1);
    assert_ne!(events[1].objects, events[2].objects);
    let avatar = creation(901, 7, "Prefabs/Player", Create::PREFAB, 0);
    let linked = decode(&ctx, frame(Opcode::RESPONSE_CREATE, &avatar)).await?;
    assert_eq!(row(&linked)["object_id"], roster["players"][1]["object_id"]);
    assert_eq!(row(&linked)["name"], "Tess");
    Ok(())
}

#[tokio::test]
async fn windward_recording_skips_account_reports_before_dispatch() -> Result<()> {
    let allowed = WindwardPlugin::default().session_profile().unwrap().allowed;
    let ctx = SharedContext::default();
    for (opcode, method) in [
        (Opcode::FORWARD_TO_OTHERS_SAVED, "SetUserData"),
        (Opcode::BROADCAST_ADMIN, "PC2"),
        (Opcode::FORWARD_TO_PLAYER, "OnWhoRP2"),
        (Opcode::FORWARD_BY_NAME, "CW"),
    ] {
        let mut body = Vec::new();
        if opcode == Opcode::FORWARD_TO_PLAYER {
            body.extend(7i32.to_le_bytes());
        }
        if opcode == Opcode::FORWARD_BY_NAME {
            text(&mut body, "Name");
        }
        body.extend(remote(11, method, 0));
        let mut wire = frame(opcode, &body);
        let packet = PacketReader.read(&mut wire, &CtxMap::new())?;
        assert!(!allowed(&packet));
        assert!(activity(&decode(&ctx, wire).await?).is_empty());
    }
    // A ship named after a method must not trigger the capture filter.
    let mut name = rename(11, "SetUserData");
    assert!(allowed(&PacketReader.read(&mut name, &CtxMap::new())?));
    Ok(())
}

#[tokio::test]
async fn windward_saved_and_forwarded_motion_link_to_the_same_ship() -> Result<()> {
    let ctx = SharedContext::default();
    let born = decode(&ctx, ship(0x123456, 5)).await?;
    let key = row(&born)["object_id"].as_u64().unwrap();
    assert!(row(&born)["name"].as_str().unwrap().contains("Sloop"));
    let player = decode(&ctx, player(5, "Coral")).await?;
    let source = Processors.object_source().unwrap();
    let card = (source.inspect)(&*ctx.read().await, key).unwrap();
    assert_eq!(card["name"], "Coral");
    assert_eq!(card["unit_name"], "Coral");
    for (live, start) in [(true, 10), (false, 6)] {
        let packet = decode(&ctx, movement(0x123456, 16., live)).await?;
        let data = row(&packet);
        assert_eq!(data["uid"], 0x123456);
        assert_eq!(data["name"], "Coral");
        assert_eq!(packet.field_bits("x"), Some(start * 8..(start + 4) * 8));
        assert_eq!(
            packet.field_bits("uid"),
            Some((start - 5) * 8..(start - 2) * 8)
        );
        assert_eq!(packet.field_bits("opcode_meaning"), None);
        assert_eq!(
            packet.field_bits("velocity/2"),
            Some((start + 23) * 8..(start + 27) * 8)
        );
        assert!(!data["opcode_meaning"].as_str().unwrap().is_empty());
        let events = activity(&packet);
        assert_eq!(events[0].path, "x");
        assert_eq!(events[0].objects[0], key);
        assert_eq!(events[0].group.as_ref().unwrap().subject, key);
    }
    let id = row(&player)["object_id"].as_u64().unwrap();
    let list = (source.list)(&*ctx.read().await);
    assert_eq!(list.len(), 2);
    assert_ne!(id, key);
    assert_eq!(
        list.iter().find(|r| r.id == key).unwrap().position,
        Some([16., 0., 24.])
    );
    Ok(())
}

#[tokio::test]
async fn windward_capture_ownership_and_combat_reference_only_their_participants() -> Result<()> {
    let ctx = SharedContext::default();
    let first = decode(&ctx, town(11, "Eastport")).await?;
    let town_id = row(&first)["object_id"].as_u64().unwrap();
    let born = decode(&ctx, ship(22, 5)).await?;
    let ship_id = row(&born)["object_id"].as_u64().unwrap();
    let changed = decode(&ctx, ownership(11, 3)).await?;
    let source = Processors.object_source().unwrap();
    assert_eq!(
        (source.inspect)(&*ctx.read().await, town_id).unwrap()["faction_id"],
        3
    );
    let event = activity(&changed).remove(0);
    assert_eq!(event.path, "faction_id");
    assert_eq!(event.objects, [town_id]);
    assert_eq!(event.object_types.as_ref(), ["Town"]);
    let hit = decode(&ctx, damage(11, 22)).await?;
    let event = activity(&hit).remove(0);
    assert_eq!(event.objects, [town_id, ship_id]);
    assert_eq!(event.object_types.as_ref(), ["Town", "Ship"]);
    assert_eq!(event.path, "health_delta");
    assert_eq!(source.references(&row(&hit)), [town_id, ship_id]);
    assert_eq!(row(&hit)["health_delta"], -0.125);
    assert_eq!(hit.field_bits(&event.path), Some(48..80));
    // Only the owner's authoritative sync determines the remaining health.
    assert!(
        (source.inspect)(&*ctx.read().await, town_id)
            .unwrap()
            .get("health")
            .is_none()
    );
    let hp = decode(&ctx, health(11, 0.875)).await?;
    assert_eq!(activity(&hp)[0].path, "health");
    assert_eq!(
        (source.inspect)(&*ctx.read().await, town_id).unwrap()["health"],
        0.875
    );
    let removed = decode(&ctx, destroy(&[11, 22])).await?;
    let events = activity(&removed);
    assert_eq!(events[0].objects, [town_id]);
    assert_eq!(events[1].objects, [ship_id]);
    assert_eq!(events[1].path, "removed/1/uid");
    assert_eq!(removed.field_bits(&events[1].path), Some(48..80));
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn windward_identity_survives_rename_but_never_zone_or_connection_reuse() -> Result<()> {
    let ctx = SharedContext::default();
    let source = Processors.object_source().unwrap();
    let mut old = None;
    for reset in 0..4 {
        match reset {
            1 => {
                decode(&ctx, destroy(&[77])).await?;
            }
            2 => {
                decode(&ctx, roster(1076)).await?;
            }
            3 => {
                connection::ConnectionProcessor.init(&mut *ctx.write().await)?;
            }
            _ => {}
        }
        let packet = decode(&ctx, ship(77, 42)).await?;
        let id = row(&packet)["object_id"].as_u64().unwrap();
        if let Some(old) = old {
            assert_ne!(id, old);
            assert!((source.inspect)(&*ctx.read().await, old).is_none());
        }
        let named = decode(&ctx, rename(77, "Vega")).await?;
        assert_eq!(row(&named)["object_id"], id);
        assert_eq!(
            (source.inspect)(&*ctx.read().await, id).unwrap()["name"],
            "Vega"
        );
        old = Some(id);
    }
    Ok(())
}

#[tokio::test]
async fn windward_bad_argument_does_not_partially_update_a_card() -> Result<()> {
    let ctx = SharedContext::default();
    let initial = decode(&ctx, ship(77, 42)).await?;
    let id = row(&initial)["object_id"].as_u64().unwrap();
    let inspect = Processors.object_source().unwrap().inspect;
    let before = inspect(&*ctx.read().await, id).unwrap();
    for field in [4usize, 5] {
        let mut bad = movement(77, 11., false);
        // Wrong argument count, then wrong X tag. The header excludes
        // four length bytes and a one-byte TNet opcode.
        bad[5 + field] = 7;
        assert!(decode(&ctx, bad).await.is_err());
    }
    assert_eq!(inspect(&*ctx.read().await, id), Some(before));
    let mut raw = remote(77, "LocalExtension", 2);
    raw.extend([1, 1, 7]);
    text(&mut raw, "custom");
    let unknown = decode(&ctx, frame(Opcode::BROADCAST, &raw)).await?;
    assert_eq!(row(&unknown)["arguments"], json!([true, "custom"]));
    assert_eq!(activity(&unknown)[0].path, "method");
    Ok(())
}

#[tokio::test]
async fn windward_level_restart_resets_uids_but_keeps_the_roster() -> Result<()> {
    let ctx = SharedContext::default();
    decode(&ctx, roster(1075)).await?;
    let player = decode(&ctx, player(7, "Captain")).await?;
    let player_id = row(&player)["object_id"].as_u64().unwrap();
    let mut level = vec![];
    text(&mut level, "3. Procedural");
    decode(&ctx, frame(Opcode::RESPONSE_LOAD_LEVEL, &level)).await?;
    let first = decode(&ctx, ship(700, 7)).await?;
    let id = row(&first)["object_id"].as_u64().unwrap();
    let source = Processors.object_source().unwrap();
    decode(&ctx, movement(700, 32., true)).await?;
    let card = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(card["x"], 32.);
    assert!(card.get("position").is_none());
    decode(&ctx, frame(Opcode::RESPONSE_LOAD_LEVEL, &level)).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, player_id).unwrap()["name"],
        "Captain"
    );
    let next = decode(&ctx, ship(700, 7)).await?;
    assert_ne!(row(&next)["object_id"], id);
    assert_eq!(row(&next)["name"], "Captain");
    Ok(())
}
