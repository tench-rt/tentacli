mod client_mode;

use super::*;
use fixtures::*;
use opcodes::{Connectionless, Service as Op, UserMessage};
use serde_json::Value;

#[test]
fn service_and_user_message_routes_are_disjoint() -> anyhow::Result<()> {
    let ctx = CtxMap::new();
    let mut groups = command_processors();
    let mut count = |op: PacketOpcode| -> anyhow::Result<usize> {
        let mut count = 0;
        for group in &mut groups {
            count += group.get_handlers(&op, &ctx)?.len();
        }
        Ok(count)
    };
    for &id in Op::ALL {
        assert_eq!(
            count(id.into())?,
            usize::from(id != Op::SVC_BAD),
            "{:?}",
            Op::get_opcode_name(id)
        );
    }
    for &name in UserMessage::ALL {
        assert!(count(name.into())? <= 1, "Duplicate route for {name}");
    }
    assert_eq!(count("DeathMsg".into())?, 1);
    assert_eq!(count(244u8.into())?, 0);
    assert_eq!(count("ModExtension".into())?, 0);
    let mut outer = Processors.get_processors();
    assert_eq!(outer[0].get_handlers(&PacketOpcode::None, &ctx)?.len(), 1);
    assert!(outer[1].get_handlers(&PacketOpcode::None, &ctx)?.is_empty());
    assert_eq!(
        outer[1]
            .get_handlers(&Connectionless::S2C_CHALLENGE.into(), &ctx)?
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn repeated_game_messages_keep_wire_order_and_independent_ranges() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(
        &ctx,
        1,
        [
            signon(),
            register(128, "Extra", 255),
            player(1, "Jim"),
            player(2, "Quinn"),
        ]
        .concat(),
        false,
    )
    .await?;
    // A mod's unknown message contains apparent service IDs. Use its
    // declared boundary and continue at the second, independent DeathMsg.
    let mut commands = vec![92, 7, 1, 2, 1];
    commands.extend(b"usp\0");
    commands.extend([128, 3, Op::SVC_DISCONNECT, 0, 255, 92, 8, 2, 1, 0]);
    commands.extend(b"m4a1\0");
    let packet = feed(&ctx, 2, commands, false).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(
        data["commands"][1]["Extra"]["raw"],
        serde_json::json!([2, 0, 255])
    );
    assert_eq!(
        packet.field_bits("commands/0/DeathMsg/victim"),
        Some(72..80)
    );
    assert_eq!(
        packet.field_bits("commands/2/DeathMsg/victim"),
        Some(152..160)
    );
    assert_eq!(&packet.content.body[8..15], b"\x01\x02\x01usp\0");
    let log = activity::collect(&packet);
    assert_eq!(
        log.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        ["KILL", "GAME", "KILL"]
    );
    assert!(log.events[0].text.contains("Jim → Quinn") && log.events[0].text.contains("headshot"));
    assert!(log.events[2].text.contains("Quinn → Jim"));
    let source = objects::source();
    for event in &log.events {
        assert!(packet.field_bits(&event.path).is_some());
        assert!(event.objects.iter().all(|id| source.mentions(&data, *id)));
    }
    Ok(())
}

#[tokio::test]
async fn player_radio_is_readable_with_sound_caption_or_both() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, [signon(), radio_setup()].concat(), false).await?;
    let id = (objects::source().list)(&*ctx.read().await)[0].id;
    for (sequence, commands, path, text, bytes) in [
        (
            2,
            enemy_spotted(7),
            "commands/0/SendAudio/sentence",
            "Enemy spotted — Nova",
            "%!MRAD_ENEMYSPOT\0",
        ),
        (
            3,
            radio_caption(false),
            "commands/0/TextMsg/arguments/2",
            "Enemy spotted — Nova",
            "#Enemy_spotted\0",
        ),
        (
            4,
            [enemy_spotted(7), radio_caption(true)].concat(),
            "commands/1/TextMsg/arguments/3",
            "Enemy spotted — Nova · Yard",
            "#Enemy_spotted\0",
        ),
    ] {
        let packet = feed(&ctx, sequence, commands, false).await?;
        let events = activity::collect(&packet).events;
        assert_eq!(events.len(), 1);
        let event = &events[0];
        assert_eq!(event.kind, "RADIO");
        assert_eq!(event.text, text);
        assert!(!event.object_only);
        assert_eq!(event.objects, [id]);
        assert_eq!(event.object_types.as_ref(), ["Player"]);
        assert_eq!(event.path, path);
        let bits = packet.field_bits(path).unwrap();
        assert_eq!(
            &packet.content.body[bits.start / 8..bits.end / 8],
            bytes.as_bytes()
        );
    }
    // Two different teammates can report the same sighting.
    let packet = feed(
        &ctx,
        5,
        [enemy_spotted(8), radio_caption(false)].concat(),
        false,
    )
    .await?;
    assert_eq!(activity::collect(&packet).events.len(), 2);
    Ok(())
}

#[tokio::test]
async fn spectator_mode_and_win_sounds_are_distinct_from_player_radio() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, [signon(), radio_setup()].concat(), false).await?;
    for (n, token, label) in [
        (2, "#Spec_Mode3", "Free camera"),
        (3, "#Spec_NoTarget", "No player to follow"),
        (4, "#Spec_Mode4", "First person"),
    ] {
        let packet = feed(&ctx, n, center(token), false).await?;
        let event = activity::collect(&packet).events.remove(0);
        assert_eq!((event.kind, event.text.as_str()), ("CAMERA", label));
        assert_eq!(event.path, "commands/0/TextMsg/token");
    }

    // Slot zero broadcasts the result. A specific reason for the win
    // takes priority over a later generic sound, as on cs_estate.
    let sound = radio_audio(0, b"%!MRAD_terwin\0");
    let packet = feed(&ctx, 5, sound.clone(), false).await?;
    let event = activity::collect(&packet).events.remove(0);
    assert_eq!(
        (event.kind, event.text.as_str()),
        ("ROUND", "Terrorists win")
    );
    assert_eq!(event.path, "commands/0/SendAudio/sentence");
    assert_eq!(event.object_types.as_ref(), ["Team"]);
    let packet = feed(
        &ctx,
        6,
        [center("#Hostages_Not_Rescued"), sound].concat(),
        false,
    )
    .await?;
    let events = activity::collect(&packet).events;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].text, "Hostages not rescued");
    Ok(())
}

#[tokio::test]
async fn spectator_waits_for_a_player_after_an_empty_server_fallback() -> anyhow::Result<()> {
    use goldsrc::channel::{Live, Phase};

    let ctx = SharedContext::default();
    feed(&ctx, 1, [signon(), radio_setup()].concat(), false).await?;
    let cfg: config::Config = toml::from_str(include_str!("connection.toml"))?;
    let mut live = Live::new(cfg.connection);
    live.phase = Phase::Running;
    ctx.write().await.insert(live);

    // Same pair observed on an empty cs_estate server. Map structures
    // cannot be followed. A new player permits one spectator request.
    let fallback = [center("#Spec_NoTarget"), center("#Spec_Mode3")].concat();
    for (sequence, data, expected) in [
        (2, fallback.clone(), vec![]),
        (3, full(17, 100), vec![]),
        (4, full(7, 120), vec!["specmode 4"]),
        (5, fallback, vec![]),
        (6, full(7, 150), vec![]),
        (7, center("#Spec_Mode4"), vec![]),
    ] {
        let (_, sent) = exchange(&ctx, sequence, data, false).await?;
        assert_eq!(sent.len(), 1);
        let reply: Value = serde_json::from_str(&sent[0].content.json)?;
        assert_eq!(
            reply["commands"],
            serde_json::json!(expected),
            "seq {sequence}"
        );
    }
    let guard = ctx.read().await;
    assert!(!guard.get::<Game>().unwrap().waiting_for_target);
    assert!(guard.get::<Live>().unwrap().channel.queue.is_empty());
    Ok(())
}

#[tokio::test]
async fn mod_hud_messages_keep_each_text_range_and_the_next_command() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(
        &ctx,
        1,
        [signon(), register(96, "StatusText", 255)].concat(),
        false,
    )
    .await?;
    let mut messages = vec![];
    for mode in [0, 2] {
        // Channel 1, centered X, Y=0, RGBA colors and fixed point times.
        messages.extend([Op::SVC_TEMP_ENTITY, 29, 1, 0, 0xe0, 0, 0, mode]);
        messages.extend([0; 14]);
        if mode == 2 {
            messages.extend(128u16.to_le_bytes());
        }
        messages.extend(b"Survivor\nround\0");
    }
    // DRC_CMD_MESSAGE includes its subtype and a trailing NUL in size.
    messages.extend([Op::SVC_DIRECTOR, 31 + 7, 6, 0]);
    messages.extend(0x00ff4411u32.to_le_bytes());
    for value in [-1.0f32, 0.2, 0.1, 0.1, 2.5, 0.0] {
        messages.extend(value.to_le_bytes());
    }
    messages.extend(b"Nemesis\0");
    // A broken director string must end at the declared length.
    messages.extend([Op::SVC_DIRECTOR, 32, 6]);
    messages.extend([1; 31]);
    messages.extend([96, 7, 0]);
    messages.extend(b"Level\0");
    let packet = feed(&ctx, 2, messages, false).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(data["commands"][1]["SVC_TEMP_ENTITY"]["effect_time"], 128);
    assert_eq!(data["commands"][2]["SVC_DIRECTOR"]["hold_seconds"], 2.5);
    assert_eq!(
        data["commands"][3]["SVC_DIRECTOR"]["payload"]
            .as_array()
            .unwrap()
            .len(),
        31
    );
    let log = activity::collect(&packet);
    assert_eq!(log.events.len(), 4);
    for (event, text) in
        log.events
            .iter()
            .zip(["Survivor\nround", "Survivor\nround", "Nemesis", "Level"])
    {
        assert_eq!(event.kind, "HUD");
        assert!(event.objects.is_empty());
        assert_eq!(event.text, text.replace('\n', " "));
        let bits = packet.field_bits(&event.path).unwrap();
        assert_eq!(
            &packet.content.body[bits.start / 8..bits.end / 8],
            format!("{text}\0").as_bytes()
        );
    }
    Ok(())
}

#[tokio::test]
async fn infection_feed_preserves_wire_headshot_and_does_not_kill_the_target() -> anyhow::Result<()>
{
    let ctx = SharedContext::default();
    let setup = [
        signon(),
        player(1, "Jim"),
        player(2, "Quinn"),
        vec![93, 2, 228],
    ]
    .concat();
    feed(&ctx, 1, setup, false).await?;
    // Zombie Plague 4 emits this exact DeathMsg payload for an infection.
    let mut message = vec![92, 13, 1, 2, 1];
    message.extend(b"infection\0");
    let packet = feed(&ctx, 2, message, false).await?;
    let event = activity::collect(&packet).events.remove(0);
    assert_eq!(event.kind, "INFECTION");
    assert_eq!(event.path, "commands/0/DeathMsg/weapon");
    assert_eq!(packet.field_bits(&event.path), Some(88..168));
    assert_eq!(&packet.content.body[8..], b"\x01\x02\x01infection\0");
    assert!(!event.text.contains("headshot"));
    let source = objects::source();
    let target = event.objects.iter().find(|&&id| id as u16 == 2).unwrap();
    let card = (source.inspect)(&*ctx.read().await, *target).unwrap();
    assert_eq!(card["scoreboard"]["health"], 100);
    assert_eq!(card["scoreboard"]["dead"], false);

    // An ordinary kill with a custom weapon must keep its original text.
    let mut kill = vec![92, 13, 1, 2, 0];
    kill.extend(b"lightning\0");
    let packet = feed(&ctx, 3, kill, false).await?;
    let event = activity::collect(&packet).events.remove(0);
    assert_eq!(event.kind, "KILL");
    assert!(event.text.ends_with("lightning"));
    let card = (source.inspect)(&*ctx.read().await, *target).unwrap();
    assert_eq!(card["scoreboard"]["dead"], true);
    Ok(())
}

#[tokio::test]
async fn item_status_is_consistent_in_the_list_card_activity_and_packet() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let packet = feed(&ctx, 1, held_and_dropped_weapons(), false).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let snapshot = &data["commands"].as_array().unwrap().last().unwrap()["SVC_PACKETENTITIES"];
    let events = activity::collect(&packet).events;
    let source = objects::source();
    let ctx = ctx.read().await;
    let rows = (source.list)(&ctx);
    for (slot, status) in [(17, "Dropped"), (18, "On the map")] {
        let row = rows.iter().find(|row| row.id as u16 == slot).unwrap();
        let card = (source.inspect)(&ctx, row.id).unwrap();
        let update = snapshot["updates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["object_id"] == row.id)
            .unwrap();
        let event = events
            .iter()
            .find(|e| e.kind == "APPEARED" && e.objects.contains(&row.id))
            .unwrap();
        assert_eq!(card["status"], status);
        assert_eq!(card["physics"], "Affected by gravity");
        assert_eq!(card["collision"], "Detects touch");
        assert_eq!(card["name"], row.name);
        assert_eq!(update["name"], row.name);
        assert_eq!(event.text, row.name);
        assert_eq!(card.get("source_player").is_some(), slot == 17);
    }
    Ok(())
}

#[tokio::test]
async fn dropped_item_does_not_follow_the_next_player_in_the_same_slot() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, held_and_dropped_weapons(), false).await?;
    let source = objects::source();
    let item = (source.list)(&*ctx.read().await)
        .into_iter()
        .find(|row| row.id as u16 == 17)
        .unwrap();
    let card = (source.inspect)(&*ctx.read().await, item.id).unwrap();
    assert_eq!(card["source_player"], "Nova");
    feed(&ctx, 2, [player(7, ""), player(7, "Terra")].concat(), false).await?;
    let card = (source.inspect)(&*ctx.read().await, item.id).unwrap();
    assert_eq!(card["source_slot"], 7);
    assert_eq!(card["status"], "Dropped");
    assert!(card.get("source_player").is_none());
    Ok(())
}

#[tokio::test]
async fn precached_model_follows_the_object_through_updates_and_removal() -> anyhow::Result<()> {
    let source = objects::source();
    for (model, kind, name) in [
        ("models/w_ak47.mdl", "Item", "AK-47"),
        ("models/w_flashbang.mdl", "Grenade", "Flashbang"),
        ("models/w_backpack.mdl", "Bomb", "C4 backpack"),
        ("models/w_c4.mdl", "Bomb", "C4 charge"),
        ("models/chick.mdl", "Animal", "Chicken"),
        ("models/hostage.mdl", "Hostage", "Hostage"),
        ("models/hostageB.mdl", "Hostage", "Hostage"),
        ("models/scientist.mdl", "Model", "scientist.mdl"),
        ("models/zp/w_ak47.mdl", "Model", "w_ak47.mdl"),
        ("sprites/war3/custom.spr", "Sprite", "custom.spr"),
        ("*23", "Structure", "Map structure *23"),
    ] {
        let ctx = SharedContext::default();
        let setup = [signon(), fixtures::models(&[(9, model)])].concat();
        feed(&ctx, 1, setup, false).await?;
        let first = feed(&ctx, 2, with_model(17, 9), false).await?;
        let entity = (source.list)(&*ctx.read().await).remove(0);
        assert_eq!(entity.kind, kind, "{model}");
        assert!(
            entity.name.contains(name) && entity.name.contains("#17"),
            "{model}"
        );
        let card = (source.inspect)(&*ctx.read().await, entity.id).unwrap();
        assert_eq!(card["model"], model);
        assert_eq!(card["object_type"], kind);
        // The movement and removal contain no model index. Both must
        // retain the same type in Activity and in the packet filter.
        let movement = feed(&ctx, 3, update(2, 17, Some(12)), false).await?;
        let removal = feed(&ctx, 4, update(3, 17, None), false).await?;
        for (packet, action) in [
            (first, "APPEARED"),
            (movement, "MOVEMENT"),
            (removal, "LEFT VIEW"),
        ] {
            let event = activity::collect(&packet).events.remove(0);
            assert_eq!(event.kind, action);
            assert_eq!(event.objects, [entity.id]);
            assert_eq!(event.object_types.as_ref(), [kind]);
            assert!(event.text.contains(name));
            let value: Value = serde_json::from_str(&packet.content.json)?;
            assert!(source.mentions(&value, entity.id));
            assert!(packet.field_bits(&event.path).is_some());
        }
        assert!((source.inspect)(&*ctx.read().await, entity.id).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn baseline_full_delta_and_removal_follow_the_selected_frame() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, signon(), false).await?;
    // Entity 17 has model 42 in the baseline. Its full snapshot transmits
    // only X, so the model belongs on the card, not in the field offsets.
    let mut bits = Bits::default();
    bits.push(17, 11);
    bits.push(1, 2);
    bits.push(1, 3);
    bits.push(2, 8);
    bits.push(42, 10);
    bits.push(65535, 16);
    bits.push(0, 6);
    let mut baseline = vec![Op::SVC_SPAWNBASELINE];
    baseline.extend(bits.finish());
    feed(&ctx, 2, baseline, false).await?;
    let source = objects::source();
    assert!((source.list)(&*ctx.read().await).is_empty());
    let first = feed(&ctx, 254, full(17, -4), false).await?;
    let entity = (source.list)(&*ctx.read().await).remove(0);
    assert!(entity.name.contains("model 42"));
    assert_eq!(entity.position, Some([-4., 0., 0.]));
    assert_eq!(
        first.field_bits("commands/0/SVC_PACKETENTITIES/updates/0/fields/origin[0]"),
        Some(106..122)
    );
    let moved = feed(&ctx, 255, update(254, 17, Some(12)), false).await?;
    let event = activity::collect(&moved).events.remove(0);
    assert_eq!(event.objects, [entity.id]);
    assert_eq!(moved.field_bits(&event.path), Some(113..129));
    assert_eq!(event.group.unwrap().subject, entity.id);
    // A truncated update must not overwrite the valid frame.
    let mut short = update(255, 17, Some(13));
    short.pop();
    let bad = feed(&ctx, 256, short, false).await?;
    assert!(bad.content.json.contains("decode_error"));
    assert_eq!(
        (source.inspect)(&*ctx.read().await, entity.id).unwrap()["position"][0],
        12.0
    );
    assert!(ctx.read().await.get::<State>().unwrap().want_full);
    let removed = feed(&ctx, 257, update(255, 17, None), false).await?;
    assert_eq!(activity::collect(&removed).events[0].objects, [entity.id]);
    assert!((source.inspect)(&*ctx.read().await, entity.id).is_none());
    feed(&ctx, 258, full(17, 8), false).await?;
    assert_ne!((source.list)(&*ctx.read().await)[0].id, entity.id);
    Ok(())
}

#[tokio::test]
async fn delayed_ack_can_restore_an_earlier_position_without_an_explicit_update()
-> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, signon(), false).await?;
    let source = objects::source();
    feed(&ctx, 255, full(17, 8), false).await?;
    feed(&ctx, 256, update(255, 17, Some(12)), false).await?;
    // At 257 the server still references 255. No updates means X goes
    // back to 8. The base sequence is the only field behind that change.
    let base_only = vec![Op::SVC_DELTAPACKETENTITIES, 1, 0, 255, 0, 0];
    let restored = feed(&ctx, 257, base_only.clone(), false).await?;
    let event = activity::collect(&restored).events.remove(0);
    assert_eq!(event.kind, "MOVEMENT");
    assert_eq!(event.path, "commands/0/SVC_DELTAPACKETENTITIES/from");
    assert_eq!(restored.field_bits(&event.path), Some(80..88));
    let old = (source.list)(&*ctx.read().await).remove(0);
    assert_eq!(old.position, Some([8., 0., 0.]));
    assert!(event.objects.contains(&old.id));
    feed(&ctx, 258, update(255, 17, None), false).await?;
    let duplicate = feed(&ctx, 259, update(255, 17, None), false).await?;
    assert!(activity::collect(&duplicate).events.is_empty());
    let returned = feed(&ctx, 260, base_only, false).await?;
    let new = (source.list)(&*ctx.read().await).remove(0);
    assert_eq!(new.id, old.id + (1 << 16));
    assert_eq!(activity::collect(&returned).events[0].objects, [new.id]);
    Ok(())
}

#[tokio::test]
async fn malformed_or_unregistered_payloads_keep_only_valid_field_ranges() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(&ctx, 1, signon(), false).await?;
    // A one-byte DeathMsg must end at its declared boundary. The following
    // registered HLTV command is valid even though the death is truncated.
    let bad = feed(&ctx, 2, vec![92, 1, 2, 93, 0, 0], false).await?;
    let data: Value = serde_json::from_str(&bad.content.json)?;
    assert_eq!(
        data["commands"][0]["DeathMsg"]["raw"],
        serde_json::json!([2])
    );
    assert_eq!(bad.field_bits("commands/0/DeathMsg/raw"), Some(64..72));
    assert_eq!(bad.field_bits("commands/1/HLTV/value"), Some(80..88));
    assert_eq!(activity::collect(&bad).events[0].kind, "ROUND");
    // No registration means no recoverable length. Keep all remaining
    // bytes, including values that look like the start of another command.
    let unknown = feed(&ctx, 3, vec![250, 93, 0, 0, 255], false).await?;
    assert_eq!(&unknown.content.body[8..], &[93, 0, 0, 255]);
    assert_eq!(
        unknown.field_bits("commands/0/UNREGISTERED_250/raw"),
        Some(64..96)
    );
    assert!(activity::collect(&unknown).events.is_empty());
    let bad_delta = feed(
        &ctx,
        4,
        vec![Op::SVC_DELTAPACKETENTITIES, 1, 0, 3, 0, 0],
        false,
    )
    .await?;
    assert!(
        bad_delta
            .field_bits("commands/0/SVC_DELTAPACKETENTITIES/count")
            .is_none()
    );
    assert_eq!(
        bad_delta.field_bits("commands/0/SVC_DELTAPACKETENTITIES/raw"),
        Some(64..104)
    );
    Ok(())
}

#[tokio::test]
async fn changing_map_or_player_does_not_reassign_a_pin() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let source = objects::source();
    feed(&ctx, 1, [signon(), player(1, "Xavier")].concat(), false).await?;
    let old = (source.list)(&*ctx.read().await)[0].id;
    feed(&ctx, 2, player(1, "Zim"), false).await?;
    assert_eq!(
        (source.inspect)(&*ctx.read().await, old).unwrap()["name"],
        "Zim"
    );
    feed(&ctx, 3, player(1, ""), false).await?;
    feed(&ctx, 4, player(1, "Erik"), false).await?;
    assert!((source.inspect)(&*ctx.read().await, old).is_none());
    let active = (source.list)(&*ctx.read().await)[0].id;
    let mut reconnect = vec![Op::SVC_STUFFTEXT];
    reconnect.extend(b"reconnect\n\0");
    feed(&ctx, 5, reconnect, false).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());
    feed(
        &ctx,
        6,
        [server_info("maps/cs_office.bsp"), player(1, "Xavier")].concat(),
        false,
    )
    .await?;
    assert!((source.inspect)(&*ctx.read().await, active).is_none());
    assert!(
        ctx.read()
            .await
            .get::<State>()
            .unwrap()
            .registered
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn slot_reuse_before_the_next_snapshot_clears_the_previous_card() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let source = objects::source();
    feed(&ctx, 1, [signon(), player(2, "Nova")].concat(), false).await?;
    feed(
        &ctx,
        2,
        [full(2, 12), vec![91, 4, 2, b'C', b'T', 0]].concat(),
        false,
    )
    .await?;
    let old = (source.list)(&*ctx.read().await).remove(0);
    let former_team = (source.list)(&*ctx.read().await)
        .into_iter()
        .find(|r| r.name == "CT")
        .unwrap();
    assert_eq!(old.position, Some([12., 0., 0.]));
    // HLDS can directly replace a user ID, with no preceding empty entry.
    let mut new_user = player(2, "Erik");
    new_user[2..6].copy_from_slice(&602u32.to_le_bytes());
    let change = feed(&ctx, 3, new_user, false).await?;
    let new = (source.list)(&*ctx.read().await).remove(0);
    assert_ne!(old.id, new.id);
    assert_eq!(new.name, "Erik");
    assert_eq!(new.position, None);
    let log = activity::collect(&change);
    assert_eq!(log.events[0].objects, [old.id, former_team.id]);
    assert_eq!(log.events[1].objects, [new.id]);
    assert_eq!(change.field_bits(&log.events[0].path), Some(72..104));
    feed(&ctx, 4, update(2, 2, Some(-8)), false).await?;
    assert_eq!(
        (source.list)(&*ctx.read().await)[0].position,
        Some([-8., 0., 0.])
    );
    Ok(())
}

#[tokio::test]
async fn team_card_uses_current_members_and_confirmed_scoreboard_values() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let source = objects::source();
    let mut setup = [
        signon(),
        register(96, "ScoreAttrib", 2),
        register(97, "ScoreInfo", 9),
        player(1, "Nova"),
        player(2, "Jim"),
        player(3, "Erik"),
        team_score("CT", 3),
        score_info(1, 2, -1, 2),
        score_info(3, 1, 8, 1),
    ]
    .concat();
    // Jim's TeamInfo arrives before his scoreboard values and life state.
    setup.extend([91, 4, 2, b'C', b'T', 0, 96, 1, 0]);
    feed(&ctx, 1, setup, false).await?;
    let rows = (source.list)(&*ctx.read().await);
    let ct = rows.iter().find(|r| r.name == "CT").unwrap().id;
    let t = rows.iter().find(|r| r.name == "TERRORIST").unwrap().id;
    let card = (source.inspect)(&*ctx.read().await, ct).unwrap();
    assert_eq!(card["player_count"], 2);
    assert_eq!(card["score"], 3);
    assert!(card["frags"].is_null() && card["alive_count"].is_null());
    assert!((source.inspect)(&*ctx.read().await, t).unwrap()["score"].is_null());

    let mut update = score_info(2, 2, 4, 1);
    update.extend([96, 2, 0]);
    feed(&ctx, 2, update, false).await?;
    let card = (source.inspect)(&*ctx.read().await, ct).unwrap();
    assert_eq!(card["frags"], 3);
    assert_eq!(card["deaths"], 3);
    assert_eq!(card["alive_count"], 2);

    let mut kill = vec![92, 7, 3, 2, 0];
    kill.extend(b"usp\0");
    let packet = feed(&ctx, 3, kill, false).await?;
    let event = activity::collect(&packet).events.remove(0);
    assert!(event.objects.contains(&ct) && event.objects.contains(&t));
    let card = (source.inspect)(&*ctx.read().await, ct).unwrap();
    assert_eq!(card["alive_count"], 1);
    assert_eq!(card["player_count"], 2);
    // A kill alone must not invent a ScoreInfo update or a round win.
    assert_eq!(card["deaths"], 3);
    assert_eq!(card["score"], 3);

    let packet = feed(&ctx, 4, score_info(2, 1, 4, 2), false).await?;
    let event = activity::collect(&packet).events.remove(0);
    assert!(event.objects.contains(&ct) && event.objects.contains(&t));
    let card = (source.inspect)(&*ctx.read().await, ct).unwrap();
    assert_eq!(card["player_count"], 1);
    assert_eq!(card["frags"], -1);
    assert_eq!(card["members"][0]["name"], "Nova");
    let packet = feed(&ctx, 5, player(1, ""), false).await?;
    assert!(activity::collect(&packet).events[0].objects.contains(&ct));
    let card = (source.inspect)(&*ctx.read().await, ct).unwrap();
    assert_eq!(card["player_count"], 0);
    assert_eq!(card["score"], 3);
    assert!(card["members"].as_array().unwrap().is_empty());
    Ok(())
}

#[tokio::test]
async fn team_card_separates_hltv_from_spectating_players() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let source = objects::source();
    let mut setup = [signon(), player(1, "Nova")].concat();
    // The proxy has a slot and a name, but no player behind it.
    setup.extend([Op::SVC_UPDATEUSERINFO, 15]);
    setup.extend(116u32.to_le_bytes());
    setup.extend(b"\\name\\Relay\\*hltv\\1\0");
    setup.extend([0; 16]);
    for slot in [1, 16] {
        setup.extend([91, 11, slot]);
        setup.extend(b"SPECTATOR\0");
    }
    feed(&ctx, 1, setup, false).await?;
    let guard = ctx.read().await;
    let spectators = (source.list)(&guard)
        .into_iter()
        .find(|r| r.name == "SPECTATOR")
        .unwrap();
    let card = (source.inspect)(&guard, spectators.id).unwrap();
    assert_eq!(card["player_count"], 1);
    assert_eq!(card["hltv_count"], 1);
    assert_eq!(card["members"].as_array().unwrap().len(), 2);
    assert!(card["score"].is_null() && card["alive_count"].is_null());
    Ok(())
}

#[tokio::test]
async fn restart_countdown_keeps_the_score_until_round_start() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let source = objects::source();
    feed(
        &ctx,
        1,
        [
            signon(),
            player(2, "Nova"),
            register(96, "TextMsg", 255),
            register(97, "ScoreInfo", 9),
        ]
        .concat(),
        false,
    )
    .await?;
    let mut entries = vec![93, 0, 0];
    entries.extend(score_info(2, 2, 4, 3));
    entries.extend(team_score("CT", 6));
    entries.extend([94, 80, 0, 8, 0, 0, 0, 1]);
    feed(&ctx, 2, entries, false).await?;
    let rows = (source.list)(&*ctx.read().await);
    let player = rows.iter().find(|r| r.kind == "Player").unwrap();
    let team = rows.iter().find(|r| r.name == "CT").unwrap();
    let bomb = rows.iter().find(|r| r.kind == "Objective").unwrap();
    let mut countdown = Vec::new();
    for text in ["#Game_will_restart_in", "#Game_will_restart_in_console"] {
        countdown.extend([96, (text.len() + 2) as u8, 4]);
        countdown.extend(text.bytes().chain([0]));
    }
    let announcement = feed(&ctx, 3, countdown, false).await?;
    assert_eq!(activity::collect(&announcement).events.len(), 1);
    assert_eq!(
        (source.inspect)(&*ctx.read().await, team.id).unwrap()["score"],
        6
    );
    feed(&ctx, 4, vec![93, 0, 228, 93, 0, 0], false).await?;
    let guard = ctx.read().await;
    let card = (source.inspect)(&guard, team.id).unwrap();
    assert_eq!(card["observed_round"], 1);
    assert!(card["score"].is_null());
    assert!((source.inspect)(&guard, player.id).unwrap()["scoreboard"]["frags"].is_null());
    assert!((source.inspect)(&guard, bomb.id).is_none());
    assert_ne!(guard.get::<State>().unwrap().id(objects::BOMB), bomb.id);
    Ok(())
}

#[tokio::test]
async fn reliable_carrier_and_clock_survive_the_late_round_marker() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(
        &ctx,
        1,
        [
            signon(),
            player(1, "Nova"),
            register(96, "ScoreAttrib", 2),
            register(97, "BombPickup", 0),
            register(98, "RoundTime", 2),
        ]
        .concat(),
        false,
    )
    .await?;
    // de_dust2 sequence 823 carries reliable updates ahead of the HLTV pair.
    let packet = feed(
        &ctx,
        823,
        vec![96, 1, 2, 97, 98, 40, 0, 93, 0, 228, 93, 0, 0],
        false,
    )
    .await?;
    let events = activity::collect(&packet).events;
    let bomb = events[0]
        .objects
        .iter()
        .find(|id| **id as u16 == objects::BOMB)
        .unwrap();
    let ctx_read = ctx.read().await;
    let card = (objects::source().inspect)(&ctx_read, *bomb).unwrap();
    assert_eq!(card["carrier"], "Nova");
    let game = ctx_read.get::<Game>().unwrap();
    assert_eq!(game.seconds, Some((40, 823)));
    assert_eq!(game.stats[&1].dead, Some(false));
    drop(ctx_read);
    // A repeat of the same ScoreAttrib must not create another pickup.
    let repeat = feed(&ctx, 824, vec![96, 1, 2], false).await?;
    assert!(activity::collect(&repeat).events.is_empty());
    Ok(())
}

#[tokio::test]
async fn hostage_position_follows_only_a_unique_matching_model() -> anyhow::Result<()> {
    for duplicate in [false, true] {
        let ctx = SharedContext::default();
        feed(
            &ctx,
            1,
            [
                signon(),
                register(96, "HostagePos", 8),
                register(97, "HostageK", 1),
                fixtures::models(&[(9, "models/hostage.mdl")]),
            ]
            .concat(),
            false,
        )
        .await?;
        // The radar index is 1. Its precached model is 9 on edict 66.
        // A second candidate in the same position makes the link ambiguous.
        let mut bits = Bits::default();
        let count = if duplicate { 2u8 } else { 1u8 };
        for i in 0..count {
            bits.push(0, 1);
            bits.push(1, 1);
            bits.push(66 + u32::from(i), 11);
            bits.push(0, 2);
            bits.push(1, 3);
            bits.push(3, 8); // X and modelindex
            bits.push(0, 1);
            bits.push(64, 15);
            bits.push(9, 10);
        }
        bits.push(0, 16);
        let mut spawn = vec![
            96,
            1,
            1,
            64,
            0,
            0,
            0,
            0,
            0,
            Op::SVC_PACKETENTITIES,
            count,
            0,
        ];
        spawn.extend(bits.finish());
        spawn.extend([93, 0, 228, 93, 0, 0]);
        let packet = feed(&ctx, 2, spawn, false).await?;
        let source = objects::source();
        let id = activity::collect(&packet).events[0].objects[0];
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["hostage_number"], 1);
        if duplicate {
            assert!(card.get("entity_id").is_none());
            continue;
        }
        assert_eq!(card["entity_id"], 66);
        let movement = feed(&ctx, 3, update(2, 66, Some(12)), false).await?;
        assert!(activity::collect(&movement).events[0].objects.contains(&id));
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["position"][0], 12.0);
        feed(&ctx, 4, vec![97, 1], false).await?;
        assert!((source.inspect)(&*ctx.read().await, id).is_none());
    }
    Ok(())
}

#[tokio::test]
async fn bomb_and_round_actions_use_real_signals() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    feed(
        &ctx,
        1,
        [
            signon(),
            register(96, "TextMsg", 255),
            register(97, "BombPickup", 0),
        ]
        .concat(),
        false,
    )
    .await?;
    // The pair of global HLTV markers starts one round. The subsequent
    // planted flag is a stronger signal than a generic radar reset.
    let mut commands = vec![93, 0, 228, 93, 0, 0, 94];
    for c in [-80i16, 160, 40] {
        commands.extend(c.to_le_bytes());
    }
    commands.extend([1, 97, 96, 16, 4]);
    commands.extend(b"#Target_Bombed\0");
    let packet = feed(&ctx, 2, commands, false).await?;
    let activities = activity::collect(&packet);
    let events: Vec<_> = activities
        .events
        .iter()
        .filter(|e| !e.object_only)
        .collect();
    assert_eq!(
        events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        ["ROUND", "BOMB", "BOMB", "ROUND"]
    );
    let id = events[1].objects[0];
    assert!(events[2].objects.contains(&id));
    let card = (objects::source().inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(card["status"], "exploded");
    assert_eq!(card["position"][0], -10.);
    assert_eq!(ctx.read().await.get::<Game>().unwrap().round, 1);
    Ok(())
}
