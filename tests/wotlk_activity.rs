#![cfg(feature = "wow-wotlk")]

use serde_json::Value;
use tentacli::client::{Activity, CtxMap, Packet, PacketType, ProcessorPlugin, SharedContext};
use tentacli::plugins::games::wow::wotlk::{opcodes::Opcode, realm::Processors};

async fn incoming(opcode: u16, body: &[u8]) -> anyhow::Result<Packet> {
    let mut packet = Packet::default();
    packet.set_opcode(opcode.into());
    packet.set_body(body.to_vec());
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
        processor.process(&mut packet, ctx.clone()).await?;
    }
    Ok(packet)
}

fn outgoing(opcode: u32, body: &[u8]) -> anyhow::Result<Packet> {
    let mut packet = Packet::default();
    packet.set_type(PacketType::Outgoing);
    packet.set_opcode(opcode.into());
    packet.set_body(body.to_vec());
    for processor in Processors.get_processors() {
        processor.inspect_outgoing(&mut packet, &CtxMap::default())?;
    }
    Ok(packet)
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

#[tokio::test]
async fn activity_social_messages_keep_utf8_targets_and_skip_addon_traffic() -> anyhow::Result<()> {
    let mut body = vec![1];
    body.extend(0u32.to_le_bytes());
    body.extend(42u64.to_le_bytes());
    body.extend([0; 4]);
    body.extend(17u64.to_le_bytes());
    let line = "Привет!\0";
    body.extend((line.len() as u32).to_le_bytes());
    body.extend(line.as_bytes());
    body.push(0);
    let packet = incoming(Opcode::SMSG_MESSAGECHAT, &body).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "CHAT");
    assert!(event.text.ends_with("Привет!"));
    assert_eq!(event.objects, [42, 17]);
    assert_eq!(
        packet.field_bits(&event.path),
        Some(232..232 + 8 * line.len())
    );
    body[0] = 10;
    assert_eq!(
        activity(&incoming(Opcode::SMSG_MESSAGECHAT, &body).await?)[0].kind,
        "EMOTE"
    );
    body[0] = 0;
    assert!(activity(&incoming(Opcode::SMSG_MESSAGECHAT, &body).await?).is_empty());
    body[0] = 4;
    body[1..5].fill(0xff);
    assert!(activity(&incoming(Opcode::SMSG_MESSAGECHAT, &body).await?).is_empty());

    let mut whisper = 7u32.to_le_bytes().to_vec();
    whisper.extend([0; 4]);
    whisper.extend(b"Robin\0Hello\0");
    let sent = outgoing(Opcode::CMSG_MESSAGECHAT, &whisper)?;
    assert!(activity(&sent)[0].text.contains("Robin"));
    whisper[4..8].fill(0xff);
    whisper[14] = 0xff;
    assert!(activity(&outgoing(Opcode::CMSG_MESSAGECHAT, &whisper)?).is_empty());

    let mut gesture = 42u64.to_le_bytes().to_vec();
    gesture.extend(3u32.to_le_bytes());
    gesture.extend(2u32.to_le_bytes());
    gesture.extend(4u32.to_le_bytes());
    gesture.extend(b"Fox\0");
    let packet = incoming(Opcode::SMSG_TEXT_EMOTE, &gesture).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "EMOTE");
    assert!(event.text.ends_with("ANGRY → Fox"));
    assert_eq!(event.objects, [42]);
    let mut wave = 3u32.to_le_bytes().to_vec();
    wave.extend(42u64.to_le_bytes());
    assert!(
        activity(&incoming(Opcode::SMSG_EMOTE, &wave).await?)[0]
            .text
            .contains("WAVE")
    );
    let mut earned = vec![1, 42];
    earned.extend([101u32, 0, 0].into_iter().flat_map(u32::to_le_bytes));
    let packet = incoming(Opcode::SMSG_ACHIEVEMENT_EARNED, &earned).await?;
    assert_eq!(activity(&packet)[0].kind, "ACHIEVEMENT");
    Ok(())
}

#[tokio::test]
async fn activity_crafting_uses_explicit_results_and_keeps_each_created_entry() -> anyhow::Result<()>
{
    let mut push = 42u64.to_le_bytes().to_vec();
    push.extend([1u32, 1, 1].into_iter().flat_map(u32::to_le_bytes));
    push.push(0xff);
    push.extend(
        [u32::MAX, 401, 0, 0, 2, 6]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    let packet = incoming(Opcode::SMSG_ITEM_PUSH_RESULT, &push).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "CRAFT");
    assert!(event.text.contains("#401 ×2"));
    assert_eq!(event.objects, [42]);
    assert_eq!(packet.field_bits(&event.path), Some(200..232));
    push[12] = 0;
    assert!(activity(&incoming(Opcode::SMSG_ITEM_PUSH_RESULT, &push).await?).is_empty());

    let mut log = vec![1, 42];
    log.extend(
        [900u32, 3, 24, 2, 401, 402, 157, 1, 403]
            .into_iter()
            .flat_map(u32::to_le_bytes),
    );
    let packet = incoming(Opcode::SMSG_SPELLLOGEXECUTE, &log).await?;
    let events = activity(&packet);
    assert_eq!(events.len(), 3);
    assert!(
        events
            .iter()
            .all(|e| e.kind == "CREATE_ITEM" && e.objects == [42])
    );
    assert_eq!(packet.field_bits(&events[1].path), Some(176..208));
    assert_eq!(packet.field_bits(&events[2].path), Some(272..304));
    log[14..18].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(incoming(Opcode::SMSG_SPELLLOGEXECUTE, &log).await.is_err());

    Ok(())
}

#[tokio::test]
async fn activity_enchantment_reads_owner_before_caster_and_keeps_each_guid_range()
-> anyhow::Result<()> {
    // Two different packed sizes expose a swapped field or an incorrect byte range.
    let mut body = vec![0x03, 0x34, 0x12, 0x01, 42];
    body.extend([401u32, 100].into_iter().flat_map(u32::to_le_bytes));
    let mut packet = incoming(Opcode::SMSG_ENCHANTMENTLOG, &body).await?;
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(row["target_guid"], 0x1234);
    assert_eq!(row["caster_guid"], 42);
    assert_eq!(packet.field_bits("target_guid"), Some(0..24));
    assert_eq!(packet.field_bits("caster_guid"), Some(24..40));
    assert_eq!(packet.field_bits("item_entry"), Some(40..72));
    row["object_names"] = serde_json::json!({"4660": "Rowan", "42": "Alder"});
    packet.set_json(row.to_string());
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "ENCHANT");
    assert_eq!(event.objects, [42, 0x1234]);
    assert!(event.text.contains("Alder → Rowan"), "{}", event.text);
    assert_eq!(packet.field_bits(&event.path), Some(72..104));

    // Removing an old enchantment can leave the second packed GUID empty.
    let mut clear = vec![1, 17, 0];
    clear.extend_from_slice(&body[5..]);
    let packet = incoming(Opcode::SMSG_ENCHANTMENTLOG, &clear).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.objects, [17]);
    assert!(event.text.contains("Player #17 (owner)"), "{}", event.text);
    assert_eq!(packet.field_bits("caster_guid"), Some(16..24));
    Ok(())
}

#[tokio::test]
async fn activity_item_use_survives_hidden_cast_flags_without_guessing_from_spell_alone()
-> anyhow::Result<()> {
    for (id, kind) in [
        (24869u32, "EAT"),
        (430, "DRINK"),
        (43185, "POTION"),
        (8690, "ITEM_USE"),
    ] {
        let mut go = vec![0x81, 0x23, 0x47, 1, 42, 1];
        go.extend(id.to_le_bytes());
        go.extend(1u32.to_le_bytes());
        go.extend([0; 10]);
        let event = &activity(&incoming(Opcode::SMSG_SPELL_GO, &go).await?)[0];
        assert_eq!(event.kind, kind);
        assert_eq!(event.objects, [0x4700_0000_0000_0023, 42]);
        go[2] = 0xF1;
        go[10] = 0;
        assert_eq!(
            activity(&incoming(Opcode::SMSG_SPELL_GO, &go).await?)[0].kind,
            "SPELL_GO"
        );
    }
    Ok(())
}

#[tokio::test]
async fn activity_motion_links_routes_stops_and_player_actions_to_the_mover() -> anyhow::Result<()>
{
    let mut body = vec![0xC1, 7, 0x30, 0xF1, 0];
    body.extend([1.0_f32, 2.0, -3.0].into_iter().flat_map(f32::to_le_bytes));
    body.extend(19_u32.to_le_bytes());
    body.push(1);
    let stopped = incoming(Opcode::SMSG_MONSTER_MOVE, &body).await?;
    let event = &activity(&stopped)[0];
    assert_eq!(event.kind, "MOVE_STOP");
    assert_eq!(event.group.as_ref().unwrap().action, "MOVEMENT");
    assert!(!event.object_only && event.text.contains("(1.0, 2.0, -3.0)"));
    assert_eq!(event.objects, [0xF130_0000_0000_0007]);
    *body.last_mut().unwrap() = 0;
    let flags = body.len();
    body.extend(0_u32.to_le_bytes());
    body.extend(1500_u32.to_le_bytes());
    body.extend(1_u32.to_le_bytes());
    body.extend([2.0_f32, 3.0, 4.0].into_iter().flat_map(f32::to_le_bytes));
    let route = incoming(Opcode::SMSG_MONSTER_MOVE, &body).await?;
    let event = &activity(&route)[0];
    assert_eq!(event.kind, "MONSTER_MOVE");
    assert!(!event.object_only && event.text.contains("→ (2.0, 3.0, 4.0) · 1500 ms"));
    assert_eq!(
        event.group.as_ref().unwrap().position.as_deref(),
        Some("(2.0, 3.0, 4.0)")
    );
    assert_eq!(route.field_bits(&event.path), Some(208..240));
    let mut transport = body.clone();
    transport.splice(4..4, [1, 21, 0xff]);
    let deck = incoming(Opcode::SMSG_MONSTER_MOVE_TRANSPORT, &transport).await?;
    let event = &activity(&deck)[0];
    assert!(!event.object_only && event.text.contains("on transport"));
    assert_eq!(event.objects, [0xF130_0000_0000_0007]);
    assert_eq!(deck.field_bits("transport_guid"), Some(32..48));
    assert_eq!(deck.field_bits(&event.path), Some(232..264));
    body[flags..flags + 4].copy_from_slice(&0xC0000u32.to_le_bytes());
    let cyclic = incoming(Opcode::SMSG_MONSTER_MOVE, &body).await?;
    let event = &activity(&cyclic)[0];
    assert!(event.text.contains("loop") && !event.text.contains('→'));

    let mut player = vec![1, 42];
    player.extend([0; 30]);
    for (op, kind) in [
        (Opcode::MSG_MOVE_START_FORWARD, "FORWARD"),
        (Opcode::MSG_MOVE_SET_FACING, "TURN"),
        (Opcode::MSG_MOVE_HEARTBEAT, "HEARTBEAT"),
    ] {
        let packet = incoming(op, &player).await?;
        let event = &activity(&packet)[0];
        assert!(!event.object_only && event.objects == [42]);
        assert_eq!(event.group.as_ref().unwrap().subject, 42);
        assert_eq!(event.kind, kind);
    }
    Ok(())
}

#[tokio::test]
async fn activity_melee_follows_full_and_packed_guids_and_optional_school_arrays()
-> anyhow::Result<()> {
    let attacker = 0xCD00ABu64;
    let target = 0xF130_0000_0000_0007u64;
    let full = [attacker.to_le_bytes(), target.to_le_bytes()].concat();
    let start = incoming(Opcode::SMSG_ATTACKSTART, &full).await?;
    let event = &activity(&start)[0];
    assert_eq!(
        (event.kind, event.path.as_str()),
        ("ATTACK_START", "target_guid")
    );
    assert_eq!(event.objects, [attacker, target]);
    assert_eq!(event.object_types.as_ref(), ["Player", "NPC"]);
    assert_eq!(start.field_bits(&event.path), Some(64..128));
    let request = outgoing(Opcode::CMSG_ATTACKSWING, &target.to_le_bytes())?;
    assert_eq!(activity(&request)[0].kind, "ATTACK_REQUEST");
    assert_eq!(activity(&request)[0].objects, [target]);

    let packed = [5, 0xAB, 0xCD, 0xC1, 7, 0x30, 0xF1];
    let stop = incoming(Opcode::SMSG_ATTACKSTOP, &[&packed[..], &[0; 4]].concat()).await?;
    let event = &activity(&stop)[0];
    assert_eq!(event.kind, "ATTACK_STOP");
    assert_eq!(stop.field_bits(&event.path), Some(24..56));

    let mut body = 0x22A0u32.to_le_bytes().to_vec(); // critical, absorb, resist, block
    body.extend(packed);
    body.extend(67u32.to_le_bytes());
    body.extend((-1i32).to_le_bytes());
    body.push(2);
    for (school, amount) in [(1u32, 60u32), (4, 7)] {
        body.extend(school.to_le_bytes());
        body.extend((amount as f32).to_le_bytes());
        body.extend(amount.to_le_bytes());
    }
    for value in [4i32, 5, 0, -2] {
        body.extend(value.to_le_bytes());
    }
    body.push(1);
    body.extend([0; 8]);
    body.extend(10u32.to_le_bytes());
    let swing = incoming(Opcode::SMSG_ATTACKERSTATEUPDATE, &body).await?;
    let event = &activity(&swing)[0];
    assert_eq!(event.kind, "CRIT");
    assert_eq!(event.objects, [attacker, target]);
    assert_eq!(swing.field_bits(&event.path), Some(88..120));
    let data: Value = serde_json::from_str(&swing.content.json)?;
    assert_eq!(data["resisted"][1], -2);
    assert_eq!(data["blocked"], 10);
    assert_eq!(swing.field_bits("blocked"), Some(552..584));
    body[60] = 2;
    let dodge = incoming(Opcode::SMSG_ATTACKERSTATEUPDATE, &body).await?;
    let event = &activity(&dodge)[0];
    assert_eq!(event.kind, "DODGE");
    assert_eq!(dodge.field_bits(&event.path), Some(480..488));
    body.pop();
    assert!(
        incoming(Opcode::SMSG_ATTACKERSTATEUPDATE, &body)
            .await
            .is_err()
    );
    let mut miss = 0x10u32.to_le_bytes().to_vec();
    miss.extend(packed);
    miss.extend([0; 18]); // no damage lines or conditional fields
    let packet = incoming(Opcode::SMSG_ATTACKERSTATEUPDATE, &miss).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "MISS");
    assert_eq!(packet.field_bits(&event.path), Some(0..32));
    assert_eq!(packet.field_bits("target_state"), Some(160..168));
    Ok(())
}

#[tokio::test]
async fn activity_item_cast_has_separate_launch_and_per_target_misses() -> anyhow::Result<()> {
    let item = 0x4700_0000_0000_0023u64;
    let mut header = vec![0x81, 0x23, 0x47, 1, 42, 1];
    header.extend(133u32.to_le_bytes());
    header.extend([0; 8]);
    let mut start = header.clone();
    start.extend([2, 0, 0, 0, 1, 7]); // UNIT, packed target 7
    let packet = incoming(Opcode::SMSG_SPELL_START, &start).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "ITEM_CAST");
    assert_eq!(event.objects, [item, 42, 7]);
    assert!(event.text.ends_with("→ Player #7"));
    assert_eq!(packet.field_bits(&event.path), Some(0..24));
    assert!(!packet.metadata.offsets_info.contains_key("ammo/display_id"));
    let mut ranged = start;
    ranged[10] = 0x20; // CAST_FLAG_AMMO
    let offset = ranged.len() * 8;
    ranged.extend(5996u32.to_le_bytes());
    ranged.extend(24u32.to_le_bytes());
    let packet = incoming(Opcode::SMSG_SPELL_START, &ranged).await?;
    assert_eq!(
        packet.field_bits("ammo/display_id"),
        Some(offset..offset + 32)
    );

    let mut go = header;
    go.push(1);
    go.extend(7u64.to_le_bytes());
    go.push(2);
    go.extend(8u64.to_le_bytes());
    go.extend([11, 0]); // reflect with a second result byte
    go.extend(9u64.to_le_bytes());
    go.push(7); // immune
    go.extend([0; 4]);
    let packet = incoming(Opcode::SMSG_SPELL_GO, &go).await?;
    let events = activity(&packet);
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].kind, "ITEM_USE");
    assert_eq!(events[0].objects, [item, 42, 7]);
    assert_eq!(events[1].objects, [item, 42, 8]);
    assert_eq!(events[2].objects, [item, 42, 9]);
    assert!(events[2].text.contains("IMMUNE"));
    assert_eq!(packet.field_bits(&events[2].path), Some(368..376));

    go[2] = 0xF1; // a different source GUID alone does not establish item use
    let packet = incoming(Opcode::SMSG_SPELL_GO, &go).await?;
    assert_eq!(activity(&packet)[0].kind, "SPELL_GO");
    Ok(())
}

#[tokio::test]
async fn activity_groups_hidden_spells_separately_and_preserves_each_miss() -> anyhow::Result<()> {
    let mut header = vec![1, 42, 1, 42, 0];
    header.extend(56915u32.to_le_bytes());
    header.extend(0x40101u32.to_le_bytes()); // HIDDEN_COMBATLOG | UNKNOWN9 | NO_GCD
    header.extend([0; 4]);
    let mut start = header.clone();
    start.extend([0; 4]);
    let packet = incoming(Opcode::SMSG_SPELL_START, &start).await?;
    let hidden = &activity(&packet)[0];
    assert_eq!(hidden.kind, "HIDDEN_START");
    assert_eq!(hidden.group.as_ref().unwrap().action, "HIDDEN_SPELL");
    assert_eq!(packet.content.body, start);
    assert_eq!(packet.field_bits("spell_id"), Some(40..72));

    let mut go = header.clone();
    go.extend([0; 6]); // no hits, misses or explicit targets
    let packet = incoming(Opcode::SMSG_SPELL_GO, &go).await?;
    assert_eq!(activity(&packet)[0].kind, "HIDDEN_GO");
    assert!(packet.content.json.contains("HIDDEN_COMBATLOG"));
    assert_eq!(packet.content.body, go);
    assert_eq!(packet.field_bits("cast_flags"), Some(72..104));
    go[9] = 0; // the very same spell is visible without the flag
    assert_eq!(
        activity(&incoming(Opcode::SMSG_SPELL_GO, &go).await?)[0].kind,
        "SPELL_GO"
    );

    header.extend([0, 1]);
    header.extend(7u64.to_le_bytes());
    header.push(7); // immune
    header.extend([0; 4]);
    let packet = incoming(Opcode::SMSG_SPELL_GO, &header).await?;
    let events = activity(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "HIDDEN_GO");
    assert_eq!(events[1].kind, "SPELL_MISS");
    assert_eq!(events[1].objects, [42, 7]);
    assert_eq!(packet.field_bits(&events[1].path), Some(216..224));
    Ok(())
}

#[tokio::test]
async fn activity_spell_results_do_not_infer_damage_from_cast_or_heal() -> anyhow::Result<()> {
    let mut prefix = vec![1, 9, 1, 42];
    prefix.extend(17u32.to_le_bytes());
    prefix.extend(120u32.to_le_bytes());
    let mut damage = prefix.clone();
    damage.extend([0; 24]);
    let packet = incoming(Opcode::SMSG_SPELLNONMELEEDAMAGELOG, &damage).await?;
    let hit = &activity(&packet)[0];
    assert_eq!(hit.kind, "SPELL_DAMAGE");
    assert_eq!(hit.objects, [42, 9]);
    assert_eq!(packet.field_bits(&hit.path), Some(64..96));
    let mut heal = prefix;
    heal.extend([0; 10]);
    let packet = incoming(Opcode::SMSG_SPELLHEALLOG, &heal).await?;
    let result = &activity(&packet)[0];
    assert_eq!(result.kind, "HEAL");
    assert!(result.text.contains("120"));
    let packet = incoming(Opcode::SMSG_SPELL_FAILURE, &[1, 42, 1, 17, 0, 0, 0, 5]).await?;
    assert_eq!(activity(&packet)[0].path, "reason");
    let packet = incoming(Opcode::SMSG_CAST_RESULT, &[1, 17, 0, 0, 0, 5]).await?;
    assert_eq!(activity(&packet)[0].path, "result");
    Ok(())
}

#[tokio::test]
async fn activity_periodic_health_and_power_effects_preserve_wire_order() -> anyhow::Result<()> {
    let mut body = vec![1, 21, 1, 20];
    body.extend(42u32.to_le_bytes());
    body.extend(3u32.to_le_bytes());
    for v in [24u32, 0, 100, 3, 99, 0, 4, 0, 0] {
        body.extend(v.to_le_bytes());
    }
    body.push(1);
    for v in [8u32, 33, 0, 0] {
        body.extend(v.to_le_bytes());
    }
    body.push(0);
    let packet = incoming(Opcode::SMSG_PERIODICAURALOG, &body).await?;
    let events = activity(&packet);
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].kind, "PERIODIC_POWER");
    assert!(events[0].text.contains("100 Mana"));
    assert!(
        events
            .iter()
            .all(|e| e.group.as_ref().unwrap().subject == 21)
    );
    assert_eq!(events[0].objects, [20, 21]);
    assert_eq!(events[1].kind, "PERIODIC_DMG");
    assert_eq!(events[2].kind, "PERIODIC_HEAL");
    assert_eq!(packet.field_bits(&events[0].path), Some(160..192));
    assert_eq!(packet.field_bits(&events[1].path), Some(224..256));
    assert_eq!(packet.field_bits(&events[2].path), Some(424..456));
    body[12] = 255;
    assert!(incoming(Opcode::SMSG_PERIODICAURALOG, &body).await.is_err());
    Ok(())
}

#[tokio::test]
async fn activity_standalone_spell_misses_use_full_target_guids() -> anyhow::Result<()> {
    let mut body = 42u32.to_le_bytes().to_vec();
    body.extend(20u64.to_le_bytes());
    body.push(0);
    body.extend(2u32.to_le_bytes());
    for (target, result) in [(21u64, 11), (22, 7)] {
        body.extend(target.to_le_bytes());
        body.push(result);
    }
    let packet = incoming(Opcode::SMSG_SPELLLOGMISS, &body).await?;
    let events = activity(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].objects, [20, 21]);
    assert_eq!(events[1].objects, [20, 22]);
    assert_eq!(packet.field_bits(&events[1].path), Some(272..280));
    body[13..17].fill(0xFF);
    assert!(incoming(Opcode::SMSG_SPELLLOGMISS, &body).await.is_err());
    Ok(())
}

#[tokio::test]
async fn activity_gossip_vendor_and_choices_use_the_object_guid_not_menu_or_item_ids()
-> anyhow::Result<()> {
    let npc = 0xF130_0000_0A00_0001u64;
    let mut menu = npc.to_le_bytes().to_vec();
    let hello = outgoing(Opcode::CMSG_GOSSIP_HELLO, &menu)?;
    assert_eq!(activity(&hello)[0].kind, "TALK_REQUEST");
    menu.extend(11u32.to_le_bytes());
    menu.extend(3u32.to_le_bytes());
    let choice = outgoing(Opcode::CMSG_GOSSIP_SELECT_OPTION, &menu)?;
    let event = &activity(&choice)[0];
    assert_eq!(event.objects, [npc]);
    assert_eq!(choice.field_bits(&event.path), Some(96..128));
    menu.extend(1u32.to_le_bytes());
    menu.extend([0; 10]);
    menu.extend("Café\0\0".as_bytes());
    menu.extend(1u32.to_le_bytes());
    menu.extend([0; 17]);
    menu.extend(b"Quest\0");
    let packet = incoming(Opcode::SMSG_GOSSIP_MESSAGE, &menu).await?;
    let gossip = &activity(&packet)[0];
    assert_eq!(gossip.kind, "GOSSIP");
    assert_eq!(gossip.objects, [npc]);
    assert_eq!(packet.field_bits(&gossip.path), Some(0..64));
    assert_eq!(packet.field_bits("quests/0/title"), Some(464..512));
    let mut quests = npc.to_le_bytes().to_vec();
    quests.extend(b"Hello\0");
    quests.extend([0; 8]);
    quests.push(1);
    quests.extend(&menu[41..]);
    let packet = incoming(Opcode::SMSG_QUESTGIVER_QUEST_LIST, &quests).await?;
    let event = &activity(&packet)[0];
    assert_eq!(event.kind, "QUEST_LIST");
    assert_eq!(event.objects, [npc]);
    assert_eq!(packet.field_bits("quests/0/title"), Some(320..368));
    menu[16..20].fill(0xFF);
    assert!(incoming(Opcode::SMSG_GOSSIP_MESSAGE, &menu).await.is_err());

    let mut shop = npc.to_le_bytes().to_vec();
    shop.push(1);
    shop.extend([0; 32]);
    let packet = incoming(Opcode::SMSG_LIST_INVENTORY, &shop).await?;
    assert_eq!(activity(&packet)[0].objects, [npc]);
    assert_eq!(packet.field_bits("items/0/price_copper"), Some(200..232));
    let packet = incoming(Opcode::SMSG_LIST_INVENTORY, &[&shop[..8], &[0, 2]].concat()).await?;
    assert_eq!(packet.field_bits("error"), Some(72..80));
    Ok(())
}

#[test]
fn activity_client_targets_include_independent_packed_guids() -> anyhow::Result<()> {
    let item = 0x4000_0000_0000_0021u64;
    let mut body = vec![255, 7, 1, 42, 0, 0, 0];
    body.extend(item.to_le_bytes());
    body.extend([0; 5]);
    body.extend([0x80, 0x40, 0, 0, 1, 7, 1, 8]); // UNIT_ENEMY | LOCKED
    let packet = outgoing(Opcode::CMSG_USE_ITEM, &body)?;
    let request = &activity(&packet)[0];
    assert_eq!(request.kind, "USE_REQUEST");
    assert_eq!(request.objects, [item, 7, 8]);
    assert_eq!(packet.field_bits(&request.path), Some(56..120));
    assert_eq!(
        packet.field_bits("targets/gameobject_target"),
        Some(208..224)
    );
    assert!(outgoing(Opcode::CMSG_USE_ITEM, &body[..19]).is_err());
    let cast = outgoing(
        Opcode::CMSG_CAST_SPELL,
        &[1, 42, 0, 0, 0, 0, 2, 0, 0, 0, 1, 7],
    )?;
    assert_eq!(activity(&cast)[0].objects, [7]);
    let trade = outgoing(
        Opcode::CMSG_CAST_SPELL,
        &[1, 42, 0, 0, 0, 0, 0, 16, 0, 0, 1, 6],
    )?;
    let data: Value = serde_json::from_str(&trade.content.json)?;
    assert_eq!(data["targets"]["trade_slot"], 6);
    assert!(activity(&trade)[0].objects.is_empty());
    assert!(
        Processors
            .object_source()
            .unwrap()
            .references(&data)
            .is_empty()
    );
    assert!(activity(&outgoing(Opcode::CMSG_PING, &[0; 8])?).is_empty());
    Ok(())
}

#[tokio::test]
async fn activity_teleports_summons_and_gm_notices_are_public() -> anyhow::Result<()> {
    for (op, order) in [
        (Opcode::MSG_MOVE_TELEPORT, false),
        (Opcode::MSG_MOVE_TELEPORT_ACK, true),
    ] {
        let mut body = vec![1, 42];
        if order {
            body.extend(6u32.to_le_bytes());
        }
        body.extend([0; 10]);
        for v in [10.5f32, -7., 15., 0.4] {
            body.extend(v.to_le_bytes());
        }
        body.extend([0; 4]);
        let packet = incoming(op, &body).await?;
        let ev = &activity(&packet)[0];
        assert_eq!(ev.kind, "TELEPORT");
        assert!(!ev.object_only && ev.text.ends_with("→ (10.5, -7.0, 15.0)"));
        assert_eq!(ev.objects, [42]);
        assert_eq!(packet.field_bits(&ev.path), Some(0..16));
        assert_eq!(packet.field_bits("counter").is_some(), order);
    }
    let transfer = incoming(Opcode::SMSG_NEW_WORLD, &[0; 20]).await?;
    let ev = &activity(&transfer)[0];
    assert!(ev.kind == "NEW_WORLD" && ev.text.contains("#0"));
    let mut request = 42u64.to_le_bytes().to_vec();
    request.extend(1497u32.to_le_bytes());
    request.extend(120000u32.to_le_bytes());
    let ask = incoming(Opcode::SMSG_SUMMON_REQUEST, &request).await?;
    let ev = &activity(&ask)[0];
    assert_eq!(ev.kind, "SUMMON_REQUEST");
    assert_eq!(ev.objects, [42]);
    assert!(ev.text.contains("#1497"));
    for (flag, kind) in [(1, "SUMMON_ACCEPT"), (0, "SUMMON_DECLINE")] {
        let response = outgoing(
            Opcode::CMSG_SUMMON_RESPONSE,
            &[&request[..8], &[flag]].concat(),
        )?;
        let reply = &activity(&response)[0];
        assert_eq!(reply.kind, kind);
        assert_eq!(reply.objects, [42]);
    }
    for (line, kind) in [
        (
            "You are being summoned by |cffffffff|Hplayer:Rowan|h[Rowan]|h|r.",
            "GM_SUMMON",
        ),
        ("You are summoning Rowan.", "GM_SUMMON"),
        ("Вас призывает Rowan.", "GM_SUMMON"),
        ("You are being teleported by Rowan.", "GM_TELEPORT"),
        ("Rowan is appearing to your location.", "GM_APPEAR"),
    ] {
        let mut body = vec![0; 25];
        body.extend(((line.len() + 1) as u32).to_le_bytes());
        body.extend(line.as_bytes());
        body.extend([0; 2]);
        let packet = incoming(Opcode::SMSG_MESSAGECHAT, &body).await?;
        let ev = &activity(&packet)[0];
        assert_eq!(ev.kind, kind);
        assert!(ev.text.contains("Rowan") && !ev.text.contains("|H"));
        assert!(ev.objects.is_empty());
        // Player speech using the same words is still ordinary chat.
        body[0] = 1;
        body[5] = 42;
        assert_eq!(
            activity(&incoming(Opcode::SMSG_MESSAGECHAT, &body).await?)[0].kind,
            "CHAT"
        );
    }
    Ok(())
}

#[tokio::test]
async fn activity_other_opcodes_keep_actions_and_ignore_background_traffic() -> anyhow::Result<()> {
    let source = Processors.activity_source().unwrap();
    for op in [
        Opcode::SMSG_PONG,
        Opcode::SMSG_TIME_SYNC_REQ,
        Opcode::SMSG_UPDATE_WORLD_STATE,
        Opcode::SMSG_USERLIST_ADD,
        Opcode::SMSG_AUTH_CHALLENGE,
        Opcode::SMSG_AURA_UPDATE,
    ] {
        let mut packet = Packet::default();
        packet.set_opcode(op.into());
        assert!(source(&packet).events.is_empty(), "{op}");
    }
    let mut action = Packet::default();
    action.set_opcode(Opcode::SMSG_QUESTUPDATE_COMPLETE.into());
    let raw = &source(&action).events[0];
    assert_eq!(raw.kind, "QUESTUPDATE_COMPLETE");
    assert!(raw.path.is_empty());
    let mut start = vec![1, 42];
    start.extend(2764u32.to_le_bytes());
    start.extend(2400u32.to_le_bytes());
    let channel = incoming(Opcode::MSG_CHANNEL_START, &start).await?;
    let row = &activity(&channel)[0];
    assert_eq!(row.kind, "CHANNEL_START");
    assert_eq!(row.objects, [42]);
    assert!(row.text.contains("#2764"));
    assert_eq!(channel.field_bits(&row.path), Some(16..48));
    Ok(())
}

#[tokio::test]
async fn activity_player_visibility_follows_wire_order_and_skips_self_npcs_and_repeats()
-> anyhow::Result<()> {
    use tentacli::client::{HandlerOutput, Request};
    async fn process(ctx: &SharedContext, op: u16, body: &[u8]) -> anyhow::Result<Packet> {
        let mut packet = Packet::default();
        packet.set_opcode(op.into());
        packet.set_body(body.to_vec());
        for mut processor in Processors.get_processors() {
            if let Some(outputs) = processor.process(&mut packet, ctx.clone()).await? {
                for out in outputs {
                    if let HandlerOutput::Requests(requests) = out {
                        for req in requests {
                            if let Request::SetContext(Some(update)) = req {
                                update(&mut *ctx.write().await);
                            }
                        }
                    }
                }
            }
        }
        Ok(packet)
    }
    let ctx = SharedContext::default();
    for mut proc in Processors.get_processors() {
        proc.init(&mut *ctx.write().await)?;
    }
    let mut batch = 4u32.to_le_bytes().to_vec();
    // CREATE_OBJECT, packed GUID, object type, update flags, empty value mask.
    batch.extend([2, 1, 1, 4, 1, 0, 0]); // local character
    batch.extend([2, 1, 2, 3, 0, 0, 0]); // NPC
    batch.extend([2, 1, 3, 4, 0, 0, 0]);
    batch.extend([3, 1, 4, 4, 0, 0, 0]);
    let first = process(&ctx, Opcode::SMSG_UPDATE_OBJECT, &batch).await?;
    let events = activity(&first);
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|e| e.kind == "APPEARED" && !e.object_only)
    );
    assert_eq!(events[0].objects, [3]);
    assert_eq!(first.field_bits(&events[0].path), Some(152..168));
    assert!(activity(&process(&ctx, Opcode::SMSG_UPDATE_OBJECT, &batch).await?).is_empty());
    let mut removed = 2u32.to_le_bytes().to_vec();
    removed.extend([4, 5, 0, 0, 0, 1, 1, 1, 2, 1, 4, 1, 4, 1, 5]);
    removed.extend([3, 1, 4, 4, 0, 0, 0]);
    let packet = process(&ctx, Opcode::SMSG_UPDATE_OBJECT, &removed).await?;
    let v = activity(&packet);
    assert_eq!(v.len(), 2);
    assert_eq!(
        (v[0].kind, v[0].path.as_str()),
        ("LEFT_VIEW", "blocks/0/guids/2")
    );
    assert_eq!(v[0].objects, [4]);
    assert_eq!(
        (v[1].kind, v[1].path.as_str()),
        ("APPEARED", "blocks/1/guid")
    );
    let destroy = [3, 0, 0, 0, 0, 0, 0, 0, 0];
    let left = process(&ctx, Opcode::SMSG_DESTROY_OBJECT, &destroy).await?;
    assert_eq!(activity(&left)[0].kind, "LEFT_VIEW");
    assert!(activity(&process(&ctx, Opcode::SMSG_DESTROY_OBJECT, &destroy).await?).is_empty());
    assert_eq!(activity(&first)[0].kind, "APPEARED");
    Ok(())
}

#[tokio::test]
async fn activity_aura_snapshot_keeps_stack_caster_duration_and_each_record_offset()
-> anyhow::Result<()> {
    let mut body = vec![1, 21, 4];
    body.extend(2764u32.to_le_bytes());
    body.extend([0x21, 70, 3, 1, 42]); // duration, level, stacks, packed caster
    body.extend(12000u32.to_le_bytes());
    body.extend(3500u32.to_le_bytes());
    let single = incoming(Opcode::SMSG_AURA_UPDATE, &body).await?;
    let entry = &activity(&single)[0];
    assert_eq!(entry.kind, "AURA_UPDATE");
    assert_eq!(entry.objects, [21, 42]);
    assert_eq!(entry.group.as_ref().unwrap().subject, 21);
    assert_eq!(single.field_bits("stacks_or_charges"), Some(72..80));
    assert_eq!(single.field_bits("aura_duration"), Some(128..160));
    body.extend([5, 17, 0, 0, 0, 0x09, 60, 2]); // no caster or duration
    let snapshot = incoming(Opcode::SMSG_AURA_UPDATE_ALL, &body).await?;
    let events = activity(&snapshot);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "AURA_STATE");
    assert_eq!(events[0].objects, [21, 42]);
    assert_eq!(events[1].objects, [21]);
    assert_eq!(snapshot.field_bits(&events[0].path), Some(24..56));
    assert_eq!(snapshot.field_bits(&events[1].path), Some(168..200));
    let json: Value = serde_json::from_str(&snapshot.content.json)?;
    assert_eq!(json["aura_info"][0]["aura_duration"], 3500);
    assert_eq!(json["aura_info"][1]["stacks_or_charges"], 2);
    assert!(json["aura_info"][1].get("caster_guid").is_none());
    let removed = incoming(Opcode::SMSG_AURA_UPDATE, &[1, 21, 4, 0, 0, 0, 0]).await?;
    let entry = &activity(&removed)[0];
    assert_eq!(entry.kind, "AURA_REMOVED");
    assert_eq!(removed.field_bits(&entry.path), Some(16..24));
    assert!(!removed.content.json.contains("aura_flags"));
    assert!(
        incoming(Opcode::SMSG_AURA_UPDATE, &body[..19])
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn activity_power_groups_absolute_values_and_spell_gains_by_recipient() -> anyhow::Result<()>
{
    let packet = incoming(Opcode::SMSG_POWER_UPDATE, &[1, 21, 3, 44, 0, 0, 0]).await?;
    let value = &activity(&packet)[0];
    assert!(value.text.contains("44 Energy"));
    assert_eq!(value.group.as_ref().unwrap().subject, 21);
    let mut body = vec![1, 21, 1, 20];
    for v in [42u32, 0, 30] {
        body.extend(v.to_le_bytes());
    }
    let packet = incoming(Opcode::SMSG_SPELLENERGIZELOG, &body).await?;
    let gain = &activity(&packet)[0];
    assert!(gain.text.contains("+30 Mana"));
    assert_eq!(gain.objects, [20, 21]);
    assert_eq!(gain.group.as_ref().unwrap().subject, 21);
    assert_eq!(packet.field_bits(&gain.path), Some(96..128));
    Ok(())
}
