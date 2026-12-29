use super::super::{activity, map, pure};
use super::*;
use std::io::Write;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

mod triggers;

fn bsp() -> Vec<u8> {
    let text = br#"
    { "classname" "worldspawn" }
    { "classname" "func_button" "target" "switch" "model" "*3" }
    { "classname" "func_door" "targetname" "switch" "model" "*4" }
    { "classname" "func_door" "targetname" "switch" "model" "*5" }
    { "classname" "trigger_teleport" "model" "*6" "target" "exit" }
    { "classname" "misc_teleporter_dest" "targetname" "exit" "origin" "448 1024 40" }
    { "classname" "trigger_push" "model" "*7" "target" "apex" }
    { "classname" "target_position" "targetname" "apex" "origin" "12 34 56" }
    "#;
    bsp_with(text)
}

fn bsp_with(text: &[u8]) -> Vec<u8> {
    let mut data = b"IBSP\x2e\x00\x00\x00".to_vec();
    data.resize(8 + 17 * 8, 0);
    let models = data.len();
    data[64..68].copy_from_slice(&(models as u32).to_le_bytes());
    data[68..72].copy_from_slice(&(8u32 * 40).to_le_bytes());
    data.resize(models + 8 * 40, 0);
    let offset = models + 3 * 40;
    for (i, n) in [504.0f32, 1232.0, -128.0, 512.0, 1280.0, -80.0]
        .into_iter()
        .enumerate()
    {
        let start = offset + 4 * i;
        data[start..start + 4].copy_from_slice(&n.to_le_bytes());
    }
    let start = data.len() as u32;
    data[8..12].copy_from_slice(&start.to_le_bytes());
    data[12..16].copy_from_slice(&(text.len() as u32).to_le_bytes());
    data.extend(text);
    data
}

#[test]
fn brush_links_come_from_the_selected_map_and_bad_lumps_are_ignored() -> Result<()> {
    let mut data = bsp();
    let checksum = pure::checksum(&data);
    let map = map::read(&data[..], Some(checksum))?.brushes;
    assert_eq!(map[&3].name, "Button *3");
    assert_eq!(
        map[&3].details["description"],
        "Opens two doors on contact."
    );
    assert_eq!(map[&3].details["activation"], "TOUCH");
    assert_eq!(map[&3].details["return_delay_ms"], 1000);
    assert_eq!(map[&4].details["return_delay_ms"], 2000);
    assert_eq!(map[&4].details["activation"], "TARGET");
    assert_eq!(
        map[&4].details["description"],
        "Door controlled by Button *3."
    );
    assert_eq!(
        map[&6].details["description"],
        "Teleports to (448, 1024, 40)."
    );
    assert_eq!(
        map[&7].details["description"],
        "Launches players toward (12, 34, 56)."
    );
    assert_eq!(map[&3].center, [508.0, 1256.0, -104.0]);
    assert_eq!(
        map[&3].details["targets"],
        serde_json::json!(["Door *4", "Door *5"])
    );
    assert_eq!(map[&5].details["triggered_by"][0], "Button *3");
    assert_eq!(map[&6].details["targets"][0], "Teleport exit (448 1024 40)");
    assert_eq!(map[&7].details["targets"][0], "Target (12 34 56)");
    assert!(map::read(&data[..], Some(checksum ^ 1)).is_err());
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(map::read(&data[..], None).is_err());
    assert!(map::read(&data[..15], None).is_err());
    Ok(())
}

#[test]
fn descriptions_respect_spawn_flags_and_ambiguous_destinations() -> Result<()> {
    let data = bsp_with(
        br#"
        { "classname" "func_button" "model" "*1" "target" "gate" "wait" "0" }
        { "classname" "func_door" "model" "*2" "targetname" "gate" "spawnflags" "1" "wait" "-1" }
        { "classname" "func_door" "model" "*3" }
        { "classname" "trigger_teleport" "model" "*4" "target" "exit" }
        { "classname" "misc_teleporter_dest" "targetname" "exit" "origin" "1 2 3" }
        { "classname" "misc_teleporter_dest" "targetname" "exit" "origin" "4 5 6" }
        { "classname" "trigger_push" "model" "*5" "target" "apex" }
        { "classname" "target_position" "targetname" "apex" "origin" "NaN 42 17" }
        { "classname" "func_bobbing" "model" "*6" "spawnflags" "2" }
        { "classname" "trigger_hurt" "model" "*7" "dmg" "25" }
        "#,
    );
    let map = map::read(&data[..], None)?.brushes;
    assert_eq!(map[&1].details["description"], "Closes Door *2 on contact.");
    assert_eq!(map[&1].details["return_delay_ms"], 1000);
    assert!(!map[&2].details.contains_key("return_delay_ms"));
    assert_eq!(map[&3].details["activation"], "PROXIMITY");
    assert_eq!(map[&4].details["description"], "Players → one of 2 exits.");
    assert_eq!(
        map[&5].details["description"],
        "Launches players on contact."
    );
    assert_eq!(
        map[&6].details["description"],
        "Moves back and forth along Y."
    );
    assert_eq!(
        map[&7].details["description"],
        "Deals 25 damage per hit on contact."
    );
    Ok(())
}

#[test]
fn shared_jump_destination_is_known_even_with_multiple_map_targets() -> Result<()> {
    let data = bsp_with(
        br#"
        { "classname" "trigger_push" "model" "*1" "target" "top" }
        { "classname" "target_position" "targetname" "top" "origin" "0 1536 320" }
        { "classname" "target_position" "targetname" "top" "origin" "0.0 1536 320" }
        { "classname" "trigger_push" "model" "*2" "target" "mixed" }
        { "classname" "target_position" "targetname" "mixed" "origin" "0 1536 320" }
        { "classname" "target_position" "targetname" "mixed" }
        "#,
    );
    let map = map::read(&data[..], None)?.brushes;
    assert_eq!(
        map[&1].details["description"],
        "Launches players toward (0, 1536, 320)."
    );
    assert_eq!(map[&1].details["targets"].as_array().unwrap().len(), 2);
    assert_eq!(
        map[&2].details["description"],
        "Launches players on contact."
    );
    Ok(())
}

#[test]
fn map_supplies_authored_text_and_identifies_non_brush_targets() -> Result<()> {
    let data = bsp_with(
        br#"
        { "classname" "func_button" "model" "*3" "target" "trap" "message" "West alcove" }
        { "classname" "shooter_rocket" "targetname" "trap" "origin" "2 4 6" }
        { "classname" "custom_latch" "model" "*4" "description" "Team switch" }
        "#,
    );
    let map = map::read(&data[..], None)?.brushes;
    assert_eq!(map.len(), 2);
    assert_eq!(map[&3].details["map_message"], "West alcove");
    assert_eq!(map[&3].details["targets"][0], "Rocket trap (2 4 6)");
    assert_eq!(map[&4].details["map_description"], "Team switch");
    assert!(!map[&4].details.contains_key("description"));
    let location = world::config_json(609, "^3Railgun hall");
    assert_eq!(location["location_id"], 1);
    assert_eq!(location["name"], "Railgun hall");
    assert_eq!(location["value"], "^3Railgun hall");
    Ok(())
}

#[test]
fn map_tables_can_cross_buffer_boundaries_in_either_order() -> Result<()> {
    let mut data = bsp();
    let start = u32::from_le_bytes(data[8..12].try_into()?) as usize;
    let models = data[144..start].to_vec();
    let entities = data[start..].to_vec();
    data.truncate(144);
    for (field, table) in [(8, entities), (64, models)] {
        data.resize(
            data.len() + 16 * 1024 - (data.len() - 72) % (16 * 1024) - 5,
            0,
        );
        let offset = data.len() as u32;
        data[field..field + 4].copy_from_slice(&offset.to_le_bytes());
        data.extend(table);
    }
    let map = map::read(&data[..], Some(pure::checksum(&data)))?.brushes;
    assert_eq!(map[&3].name, "Button *3");
    assert_eq!(map[&3].center, [508.0, 1256.0, -104.0]);
    Ok(())
}

#[test]
fn unverified_or_conflicting_paks_do_not_override_the_network() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut config: Config = toml::from_str(include_str!("../connection.toml"))?;
    config.game.pak_dir = Some(dir.path().into());
    let mut game = GameState::default();
    game.update(0, r"\mapname\test")?;
    for (name, data) in [("a.pk3", bsp()), ("b.pk3", [bsp(), vec![0]].concat())] {
        let path = dir.path().join(name);
        let mut archive = ZipWriter::new(std::fs::File::create(path)?);
        archive.start_file("maps/test.bsp", SimpleFileOptions::default())?;
        archive.write_all(&data)?;
        archive.finish()?;
        if name == "a.pk3" {
            game.update(1, r"\sv_serverid\1\sv_pure\0\sv_paks\999")?;
            assert!(pure::load(&config.game, &game, 0)?.1.is_empty());
            game.update(1, r"\sv_serverid\1\sv_pure\0\sv_mapChecksum\1")?;
            assert!(pure::load(&config.game, &game, 0)?.1.is_empty());
        }
    }
    game.update(1, r"\sv_serverid\1\sv_pure\0")?;
    assert!(pure::load(&config.game, &game, 0)?.1.is_empty());
    Ok(())
}

fn gamestate(seq: u32, map: &str) -> Packet {
    gamestate_with(seq, map, |_| {})
}

fn gamestate_with(seq: u32, map: &str, baseline: impl FnOnce(&mut Writer)) -> Packet {
    message(seq, |w| write_gamestate(w, map, baseline))
}

fn write_gamestate(w: &mut Writer, map: &str, baseline: impl FnOnce(&mut Writer)) {
    w.bits(Opcode::SVC_GAMESTATE.into(), 8);
    w.bits(0, 32); // Last reliable command.
    w.bits(Opcode::SVC_CONFIGSTRING.into(), 8);
    w.bits(0, 16); // CS_SERVERINFO
    let info = format!(r"\sv_hostname\{map}\mapname\{map}\g_gametype\0");
    for byte in info.bytes().chain([0]) {
        w.bits(byte.into(), 8);
    }
    baseline(w);
    w.bits(Opcode::SVC_EOF.into(), 8); // End of gamestate records, not the datagram.
    w.bits(0, 32); // Observer slot.
    w.bits(0, 32); // Checksum feed.
}

#[cfg(feature = "recording")]
#[tokio::test]
async fn capture_sees_the_initial_gamestate_even_when_the_header_is_a_snapshot() -> Result<()> {
    use super::super::OpenArenaPlugin;

    let mut packet = message(1, |w| {
        write_gamestate(w, "arena", |_| {});
        write_snapshot(w, 1, 0, 0, |_| {});
    });
    let profile = OpenArenaPlugin::default().session_profile().unwrap();
    // Capture checks the start predicate immediately after the first processor,
    // before outgoing packets or later processors can change the session.
    let mut processors = Processors.get_processors();
    processors[0].process(&mut packet, in_game()).await?;
    assert_eq!(packet.metadata.packet_name, "SVC_SNAPSHOT");
    assert!((profile.starts)(&packet, profile.start_at));
    assert_decoded_order(&packet, 64, &["gamestate", "snapshot", "message_end"]);
    assert_eq!(field_bytes(&packet, "gamestate/map"), b"arena");
    Ok(())
}

#[tokio::test]
async fn map_is_cached_for_live_brushes_without_inventing_entities_or_offsets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.pk3");
    let mut archive = ZipWriter::new(std::fs::File::create(&path)?);
    archive.start_file("maps/test.bsp", SimpleFileOptions::default())?;
    archive.write_all(&bsp())?;
    archive.finish()?;
    let mut s = session(false);
    Arc::get_mut(&mut s.config).unwrap().game.pak_dir = Some(dir.path().into());
    let ctx = Arc::new(RwLock::new(context(s)));
    let (packet, _, _) = decode(&ctx, gamestate(1, "test")).await?;
    let events = activity::collect(&packet).events;
    assert_eq!(events[0].path, "gamestate/configstrings/0/map");
    let meta = &packet.metadata;
    let map = &meta.offsets_info[&events[0].path];
    let value = &meta.offsets_info["gamestate/configstrings/0/value"];
    assert_eq!(field_bytes(&packet, "gamestate/map"), b"test");
    assert_eq!(
        packet.field_bits("gamestate/map"),
        packet.field_bits(&events[0].path)
    );
    assert_ne!(
        packet.field_bits("gamestate/map"),
        packet.field_bits("gamestate/configstrings/0/server_name")
    );
    assert_eq!(
        field_bytes(&packet, "gamestate/configstrings/0/game_type"),
        b"0"
    );
    assert!(map.size < value.size && map.offset > value.offset);
    assert!((world::source().list)(&*ctx.read().await).is_empty());
    drop(dir);
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 81, &[(3, 40, 0), (11, 4, 8), (29, 3, 8)]);
            entity_delta(w, 83, &[(11, 9, 8), (29, 6, 8)]);
            entity_delta(w, 84, &[(11, 2, 8), (29, 3, 8)]);
        }),
    )
    .await?;
    let source = world::source();
    {
        let guard = ctx.read().await;
        let view = (source.inspect)(&guard, 81).unwrap();
        assert_eq!(view["map_class"], "func_button");
        assert_eq!(view["description"], "Opens two doors on contact.");
        assert_eq!(view["activation"], "TOUCH");
        let json: Value = serde_json::from_str(&packet.content.json)?;
        let button = &json["snapshot"]["entities"][0];
        assert_eq!(button["description"], view["description"]);
        assert_eq!(button["return_delay_ms"], 1000);
        assert!(json["snapshot"]["entities"][2].get("map_class").is_none());
        assert!(
            !packet
                .metadata
                .offsets_info
                .contains_key("snapshot/entities/0/description")
        );
        assert_eq!(view["motion"], "Stationary");
        assert_eq!(view["offset_x"], 0.0);
        let rows = (source.list)(&guard);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].position, Some([508.0, 1256.0, -104.0]));
        assert_eq!(rows[2].name, "Teleporter *6");
        assert_ne!(rows[3].name, "Button *3");
        assert!(
            !packet
                .metadata
                .offsets_info
                .contains_key("snapshot/entities/0/map_class")
        );
    }
    for (seq, trajectory, motion) in [(3, 3, "Moving"), (4, 0, "Stationary")] {
        let (packet, _, _) = decode(
            &ctx,
            snapshot(seq, 1, 0, |w| {
                entity_delta(w, 81, &[(16, trajectory, 8)]);
            }),
        )
        .await?;
        let events = activity::collect(&packet).events;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].text, format!("Button *3 · {motion}"));
        assert_eq!(events[0].path, "snapshot/entities/0/trajectory");
        assert!(events[0].details.contains(&("Description", "description")));
        let json: Value = serde_json::from_str(&packet.content.json)?;
        assert_eq!(
            json["snapshot"]["entities"][0]["description"],
            "Opens two doors on contact."
        );
    }
    handle(&ctx, gamestate(5, "other")).await?;
    let guard = ctx.read().await;
    assert!(
        Session::get(&guard)?
            .game
            .as_ref()
            .unwrap()
            .map_data
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn custom_map_replaces_descriptions_for_reused_entity_ids() -> Result<()> {
    let custom = bsp_with(
        br#"
        { "classname" "func_button" "target" "gate" "model" "*3" "health" "12" "wait" "2.5" }
        { "classname" "func_door" "targetname" "gate" "model" "*6" "angle" "-2" }
        { "classname" "custom_switch" "model" "*4" "target" "gate" }
        { "classname" "trigger_teleport" "model" "*5" "target" "out" "spawnflags" "1" }
        { "classname" "misc_teleporter_dest" "targetname" "out" "origin" "52 83 11" }
    "#,
    );
    let dir = tempfile::tempdir()?;
    let mut archive = ZipWriter::new(std::fs::File::create(dir.path().join("arena_pack.pk3"))?);
    for (name, bytes) in [
        ("maps/original.bsp", bsp()),
        ("maps/custom_arena.bsp", custom),
    ] {
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(&bytes)?;
    }
    archive.finish()?;
    let mut s = session(false);
    Arc::get_mut(&mut s.config).unwrap().game.pak_dir = Some(dir.path().into());
    let ctx = Arc::new(RwLock::new(context(s)));
    for (seq, map, description, activation, delay) in [
        (1, "original", "Opens two doors on contact.", "TOUCH", 1000),
        (3, "custom_arena", "Opens Door *6 when shot.", "SHOOT", 2500),
    ] {
        let start = gamestate_with(seq, map, |w| {
            w.bits(4, 8); // SVC_BASELINE
            entity_delta(w, 81, &[(11, 4, 8), (22, 150, 32), (29, 3, 8)]);
        });
        let (data, _, _) = handle(&ctx, start).await?;
        let button = &data["gamestate"]["baselines"][0];
        assert_eq!(button["description"], description);
        assert_eq!(button["name"], "Button *3");
        assert_eq!(button["duration_ms"], 150);
        let (data, _, _) = handle(
            &ctx,
            snapshot(seq + 1, 0, 0, |w| {
                w.bits(81, 10);
                w.bits(0, 1); // Present, with the original baseline fields.
                w.bits(0, 1);
                if map == "custom_arena" {
                    entity_delta(w, 82, &[(11, 4, 8), (29, 4, 8)]);
                    entity_delta(w, 83, &[(11, 9, 8), (29, 5, 8)]);
                }
            }),
        )
        .await?;
        let rows = &data["snapshot"]["entities"];
        assert_eq!(rows[0]["description"], description);
        let view = (world::source().inspect)(&*ctx.read().await, 81).unwrap();
        assert_eq!(view["description"], description);
        assert_eq!(view["activation"], activation);
        assert_eq!(view["movement_duration_ms"], 150);
        assert_eq!(view["return_delay_ms"], delay);
        if map == "custom_arena" {
            assert_eq!(view["activation_health"], 12);
            assert_eq!(rows[1]["map_class"], "custom_switch");
            assert!(rows[1].get("description").is_none());
            assert_eq!(rows[1]["targets"][0], "Door *6");
            assert_eq!(rows[2]["description"], "Spectators only → (52, 83, 11).");
        }
    }
    Ok(())
}

#[tokio::test]
async fn item_counts_follow_the_map_spawn_and_not_the_live_slot() -> Result<()> {
    let data = bsp_with(
        br#"
        { "classname" "item_health" "origin" "16 -0 64" "count" "5" }
        { "classname" "weapon_lightning" "origin" "16 0 64" "count" "-1" }
        { "classname" "ammo_lightning" "origin" "16 0 64" "count" "80" }
        { "classname" "item_invis" "origin" "16 0 64" "count" "20" }
        { "classname" "item_armor_body" "origin" "16 0 64" "count" "3" }
        { "classname" "item_health_large" "origin" "16 0 64" "count" "75" }
        { "classname" "item_health_large" "origin" "16 0 64" }
        "#,
    );
    let dir = tempfile::tempdir()?;
    let mut pak = ZipWriter::new(std::fs::File::create(dir.path().join("items.pk3"))?);
    pak.start_file("maps/test.bsp", SimpleFileOptions::default())?;
    pak.write_all(&data)?;
    pak.finish()?;
    let mut s = session(false);
    Arc::get_mut(&mut s.config).unwrap().game.pak_dir = Some(dir.path().into());
    let ctx = Arc::new(RwLock::new(context(s)));
    let source = world::source();
    let baseline = |w: &mut Writer| {
        w.bits(4, 8);
        // The entity starts on the floor at Z=16, below the BSP origin.
        entity_delta(
            w,
            72,
            &[
                (1, 16, 0),
                (5, 16, 0),
                (11, 2, 8),
                (24, 16, 0),
                (26, 64, 0),
                (29, 5, 8),
            ],
        );
    };
    let (packet, _, _) = decode(&ctx, gamestate_with(1, "test", baseline)).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let item = &data["gamestate"]["baselines"][0];
    assert_eq!(item["name"], "25 Health");
    assert_eq!(item["map_count"], 5);
    assert_eq!(item["description"], "Restores 5 HP up to max health.");
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("gamestate/baselines/0/map_count")
    );
    let (data, _, _) = handle(&ctx, snapshot(2, 0, 0, baseline_item)).await?;
    assert_eq!(
        data["snapshot"]["entities"][0]["description"],
        item["description"]
    );
    for (seq, model, count, text) in [
        (3, 13, Some(-1), "Base ammo 0"),
        (4, 22, Some(80), "Lightning Gun ammo by 80"),
        (5, 3, None, "100 armor"),
        (6, 6, None, "50 HP"),
        (7, 31, Some(20), "20 s"),
    ] {
        let (frame, _, _) = handle(
            &ctx,
            snapshot(seq, 1, 0, |w| {
                entity_delta(w, 72, &[(29, model, 8)]);
            }),
        )
        .await?;
        let item = &frame["snapshot"]["entities"][0];
        let view = (source.inspect)(&*ctx.read().await, 72).unwrap();
        assert_eq!(item["map_count"].as_i64(), count);
        assert_eq!(item["description"], view["description"]);
        assert!(
            item["description"].as_str().unwrap().contains(text),
            "{item}"
        );
    }
    let (frame, _, _) = handle(
        &ctx,
        snapshot(8, 1, 0, |w| {
            entity_delta(w, 72, &[(36, 1, 8)]);
        }),
    )
    .await?;
    let drop = &frame["snapshot"]["entities"][0];
    assert!(drop.get("map_count").is_none());
    assert_eq!(drop["description"], "Cloaks the player. Time left unknown.");

    let (game, _, _) = handle(&ctx, gamestate_with(9, "other", baseline)).await?;
    let item = &game["gamestate"]["baselines"][0];
    assert!(item.get("map_count").is_none());
    assert_eq!(item["description"], "Restores 25 HP up to max health.");
    Ok(())
}

#[tokio::test]
async fn camera_links_require_a_unique_matching_surface_and_preserve_wire_spans() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut s = session(false);
    Arc::get_mut(&mut s.config).unwrap().game.pak_dir = Some(dir.path().into());
    let ctx = Arc::new(RwLock::new(context(s)));
    let (packet, _, _) = decode(
        &ctx,
        gamestate_with(1, "test", |w| {
            // The camera can precede the surface. Both carry a half-turn roll.
            for (id, x, roll) in [(81, 32, 128), (82, 16, 0), (83, 16, 0), (84, 48, 0)] {
                w.bits(4, 8);
                entity_delta(w, id, &[(1, x, 0), (20, roll, 8), (24, x, 0)]);
            }
            for (id, x, roll) in [(85, 32, 128), (86, 16, 0), (87, 48, 128)] {
                w.bits(4, 8);
                entity_delta(w, id, &[(11, 6, 8), (20, roll, 8), (34, x, 0)]);
            }
        }),
    )
    .await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &data["gamestate"]["baselines"];
    assert_eq!(rows[0]["object_type"], "Camera");
    assert_eq!(rows[0]["portal_id"], 85);
    assert_eq!(rows[0]["camera_roll_deg"], 180.0);
    assert_eq!(rows[4]["camera_id"], 81);
    assert_eq!(rows[1]["object_type"], "General");
    assert!(rows[5].get("camera_id").is_none());
    assert!(rows[6].get("camera_id").is_none());
    let path = "gamestate/baselines/0/camera_roll_deg";
    assert!(packet.metadata.offsets_info.contains_key(path));
    assert!(packet.metadata.bit_ranges.contains_key(path));
    for path in packet.metadata.offsets_info.keys() {
        assert!(data.pointer(&format!("/{path}")).is_some(), "{path}");
    }
    let source = world::source();
    assert!(source.mentions(&rows[0], 85));
    assert!(source.mentions(&rows[4], 81));
    let frame = snapshot(2, 0, 0, |w| {
        w.bits(81, 10);
        w.bits(0, 1);
        w.bits(0, 1);
    });
    let (data, _, _) = handle(&ctx, frame).await?;
    assert_eq!(data["snapshot"]["entities"][0]["portal_id"], 85);
    let view = (source.inspect)(&*ctx.read().await, 81).unwrap();
    assert_eq!(view["camera_roll_deg"], 180.0);
    assert!(view.get("client_id").is_none());
    let frame = snapshot(3, 1, 0, |w| entity_delta(w, 81, &[(11, 2, 8), (29, 13, 8)]));
    let (data, _, _) = handle(&ctx, frame).await?;
    let item = &data["snapshot"]["entities"][0];
    assert_eq!(item["object_type"], "Item");
    assert!(item.get("portal_id").is_none());
    Ok(())
}
