use super::super::{
    BaronyPlugin, Processors,
    fixtures::{HOST, PLAYER, entity, safe, skill},
    tests::{context, receive},
};
use super::*;
use crate::client::prelude::{DisconnectReason, NetworkPlugin, ProcessorPlugin};
use serde_json::json;

#[test]
fn unregistered_tags_stay_in_packets() {
    let packet = frame::read(b"WXYZ", PacketType::Incoming);
    assert!(collect(&packet).events.is_empty());
}

#[tokio::test]
async fn registered_game_commands_have_activity_but_network_maintenance_does_not() {
    let source = Processors.activity_source().unwrap();
    let ctx = context();
    for &tag in Opcode::ALL {
        // A tag alone has no known actors. In particular a raw payload may
        // not turn a sequence number or a sprite into a filterable object.
        let packet = receive(&ctx, tag.as_bytes()).await.0;
        let result = source(&packet);
        let technical = matches!(
            tag,
            "SAFE"
                | "GOTP"
                | "KPAL"
                | "PNGU"
                | "PNGR"
                | "PING"
                | "SCAN"
                | "GPPR"
                | "GPPU"
                | "ENTE"
                | "NOUP"
        );
        assert_eq!(result.events.is_empty(), technical, "{tag}");
        for event in result.events {
            assert!(event.objects.is_empty() && !event.text.is_empty(), "{tag}");
        }
    }
}

#[tokio::test]
async fn safe_door_transition_is_applied_once_and_highlights_the_inner_value() {
    let ctx = context();
    let objects = Processors.object_source().unwrap();
    let id = 42;
    let first = receive(&ctx, &entity(id, 2, 8, 0, 5)).await.0;
    let appearance = collect(&first).events.remove(0);
    assert_eq!(appearance.kind, "APPEARED");
    assert_eq!(appearance.objects, [42]);
    assert_eq!(appearance.object_types.as_ref(), ["GameObject"]);
    assert_eq!(
        (objects.list)(&*ctx.read().await)[0].position,
        Some([8., 12., -1.])
    );

    // ENTS skill 3, value 1 opens a door. SAFE contributes five body bytes
    // before the UID and one-byte skill index. Its sequence is not an ID.
    let open = safe(HOST, 99, &skill(id, 3, 1));
    let packet = receive(&ctx, &open).await.0;
    let event = collect(&packet).events.remove(0);
    assert_eq!(event.objects, [42]);
    assert!(event.text.contains("Door opened"));
    assert_eq!(event.path, "packet/value");
    assert_eq!(packet.field_bits(&event.path), Some(80..112));
    let data: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(objects.selected_id(&data, "packet/uid"), Some(42));
    assert_eq!(objects.selected_id(&data, "sequence"), None);
    assert!(!objects.mentions(&data, 99));
    for ignored in [
        open,
        safe(HOST, 100, &skill(id, 3, 1)),
        safe(PLAYER, 101, &skill(id, 3, 0)),
    ] {
        assert!(collect(&receive(&ctx, &ignored).await.0).events.is_empty());
    }
    let object = (objects.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(object["state"], "open");
    assert_eq!(object["skills"]["3"], 1);
}

#[tokio::test]
async fn entity_updates_merge_across_wrap_and_reject_late_packets_until_restart() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    // A level object can receive a skill before its first position.
    receive(&ctx, &skill(42, 3, 1)).await;
    let partial = (source.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(partial["skills"]["3"], 1);
    assert!(partial.get("x").is_none());
    receive(&ctx, &entity(42, 2, 8, 0, u32::MAX)).await;
    for x in [9, 10] {
        let next = receive(&ctx, &entity(42, 2, x, 0, (x - 9) as u32)).await.0;
        let move_event = collect(&next).events.remove(0);
        let group = move_event.group.unwrap();
        assert_eq!((group.action, group.subject), ("MOVEMENT", 42));
        assert_eq!(next.field_bits(&move_event.path), Some(48..64));
    }
    let late = receive(&ctx, &entity(42, 2, 8, 0, u32::MAX)).await.0;
    assert!(collect(&late).events.is_empty());
    let last = (source.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(last["x"], 10.0);
    assert_eq!(last["skills"]["3"], 1);

    let mut remove = b"ENTD".to_vec();
    remove.extend(42_u32.to_be_bytes());
    let removed = receive(&ctx, &remove).await.0;
    assert!(collect(&removed).events[0].text.contains("Door #42"));
    receive(&ctx, &entity(42, 2, 9, 0, 2)).await;
    receive(&ctx, &skill(42, 3, 0)).await;
    assert!((source.list)(&*ctx.read().await).is_empty());

    let mut restart = b"RSTR".to_vec();
    restart.extend(0_u32.to_be_bytes()); // Server flags.
    restart.extend(53_u32.to_be_bytes()); // New game key.
    restart.extend([0; 5]); // No saved game or lobby key.
    let restarted = receive(&ctx, &restart).await.0;
    assert_eq!(collect(&restarted).events[0].kind, "RESTART");
    receive(&ctx, &entity(42, 185, 7, 0, 1)).await;
    let reused = (source.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(reused["object_type"], "Lever");
    assert!(reused.get("skills").is_none());
    BaronyPlugin::default().on_disconnect(&DisconnectReason::Requested, &mut *ctx.write().await);
    assert!((source.list)(&*ctx.read().await).is_empty());
}

#[tokio::test]
async fn level_check_keeps_objects_but_a_reload_or_new_floor_resets_them() {
    let ctx = context();
    let objects = Processors.object_source().unwrap();
    let level = |opcode: &[u8], seed: u32| {
        let mut bytes = opcode.to_vec();
        bytes.push(0); // Normal dungeon branch.
        bytes.extend(seed.to_be_bytes());
        bytes.extend(1234_u32.to_be_bytes()); // UID baseline, not an object ID.
        bytes.extend([2, 0]); // Floor number, then an empty NUL-terminated custom map name.
        bytes
    };
    let initial = receive(&ctx, &level(b"LVLC", 91)).await.0;
    assert_eq!(collect(&initial).events[0].kind, "LEVEL");
    assert!(collect(&initial).events[0].objects.is_empty());
    receive(&ctx, &entity(3, 186, 9, 0, 42)).await;
    let check = receive(&ctx, &level(b"LVLC", 91)).await.0;
    assert!(collect(&check).events.is_empty());
    assert_eq!((objects.list)(&*ctx.read().await).len(), 1);
    let reload = safe(HOST, 88, &level(b"LVLR", 91));
    assert_eq!(
        collect(&receive(&ctx, &reload).await.0).events[0].kind,
        "RELOAD"
    );
    assert!((objects.list)(&*ctx.read().await).is_empty());
    receive(&ctx, &entity(3, 186, 9, 0, 1)).await;
    assert!(collect(&receive(&ctx, &reload).await.0).events.is_empty());
    assert_eq!((objects.list)(&*ctx.read().await).len(), 1);
    let changed = receive(&ctx, &level(b"LVLC", 92)).await.0;
    assert_eq!(collect(&changed).events[0].kind, "LEVEL");
    assert!((objects.list)(&*ctx.read().await).is_empty());
}

#[tokio::test]
async fn party_stats_use_avatar_uids_instead_of_slot_numbers() {
    let ctx = context();
    let objects = Processors.object_source().unwrap();
    let mut hello = b"HELO".to_vec();
    hello.extend(1_u32.to_be_bytes());
    hello.resize(8 + 4 * 38, 0);
    // Each slot has six one-byte attributes before the fixed name.
    hello[14..18].copy_from_slice(b"Host");
    hello[52..55].copy_from_slice(b"Ada");
    let join = receive(&ctx, &hello).await.0;
    assert_eq!(collect(&join).events[0].kind, "LOBBY");
    assert!((objects.list)(&*ctx.read().await).is_empty());
    for (uid, slot) in [(31, 0), (42, 1)] {
        receive(&ctx, &entity(uid, 113, 9, slot, 1)).await;
    }
    let mut stats = b"STAT".to_vec();
    for field in [12_u16, 20, 7, 10, 9, 28, 12, 14] {
        stats.extend(field.to_be_bytes());
    }
    stats.extend([0; 16]); // Two empty slots.
    let packet = receive(&ctx, &safe(HOST, 20, &stats)).await.0;
    let events = collect(&packet).events;
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].objects, [31]);
    assert_eq!(events[1].objects, [42]);
    assert_eq!(events[1].path, "packet/players/1/hp");
    assert_eq!(packet.field_bits(&events[1].path), Some(104..120));
    assert!(events[1].text.contains("Ada"));
    let player = (objects.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(player["name"], "Ada");
    assert_eq!(player["hp"], 9);
    assert_eq!(player["mp"], 12);
    let mut mana = b"UPMP".to_vec();
    mana.extend(3_u32.to_be_bytes());
    let update = receive(&ctx, &mana).await.0;
    assert_eq!(collect(&update).events[0].objects, [42]);
    assert_eq!((objects.inspect)(&*ctx.read().await, 42).unwrap()["mp"], 3);
}

#[test]
fn filter_recognizes_uid_arrays_and_rejects_slots_sentinels_and_counters() {
    let objects = Processors.object_source().unwrap();
    let data = json!({"player": 1, "sprite": 2, "skill_2": 3, "last_entity_uid": 4,
        "uid": 0, "owner_uid": u32::MAX, "actor_uid": u32::MAX - 2, "target_uids": [8, 9], "bodypart_uids": [13],
        "event":{"possible_trigger_uid": 12}});
    assert_eq!(objects.references(&data), [8, 9, 12, 13]);
    assert_eq!(objects.selected_id(&data, "target_uids/1"), Some(9));
    assert_eq!(objects.selected_id(&data, "bodypart_uids/0"), Some(13));
}

#[tokio::test]
async fn appearance_and_stat_deltas_keep_their_full_width_and_distinct_flag_spaces() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    receive(&ctx, &entity(42, 2, 8, 0, 1)).await;
    let mut appearance = b"ENTA".to_vec();
    appearance.extend(42_u32.to_be_bytes());
    appearance.extend(70001_u32.to_be_bytes()); // ENTA has a 32-bit sprite.
    let packet = receive(&ctx, &safe(HOST, 12, &appearance)).await.0;
    let event = collect(&packet).events.remove(0);
    assert_eq!(event.objects, [42]);
    assert_eq!(packet.field_bits(&event.path), Some(72..104));
    let mut flag = b"ENTF".to_vec();
    flag.extend(42_u32.to_be_bytes());
    flag.extend([12, 1]); // Passable is bit 4 of the second packed flag byte.
    receive(&ctx, &flag).await;
    let mut stat = b"ENSF".to_vec();
    stat.extend(42_u32.to_be_bytes());
    stat.push(12);
    stat.extend(256_u32.to_be_bytes());
    let packet = receive(&ctx, &stat).await.0;
    assert_eq!(
        packet.field_bits(&collect(&packet).events[0].path),
        Some(40..72)
    );
    let row = (source.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(row["sprite"], 70001);
    assert_eq!(row["flags_8_15"], 16);
    assert_eq!(row["stat_flags"]["12"], 256);
    receive(&ctx, &entity(42, 2, 8, 0, 2)).await;
    let refreshed = (source.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(refreshed["flags_8_15"], 0);
    assert_eq!(refreshed["stat_flags"]["12"], 256);
}

#[tokio::test]
async fn doors_and_gates_share_a_filter_but_keep_their_own_actions() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    for (uid, sprite, name) in [(31, 2, "Door"), (32, 186, "Gate")] {
        let packet = receive(&ctx, &entity(uid, sprite, 16, 0, 1)).await.0;
        assert_eq!(
            collect(&packet).events[0].object_types.as_ref(),
            ["GameObject"]
        );
        let details = (source.inspect)(&*ctx.read().await, u64::from(uid)).unwrap();
        assert_eq!(details["object_type"], name);
        assert_eq!(details["object_group"], "GameObject");
        let event = receive(&ctx, &skill(uid, 3, 1)).await.0;
        assert!(
            collect(&event).events[0]
                .text
                .contains(&format!("{name} opened"))
        );
    }
    let rows = (source.list)(&*ctx.read().await);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.kind == "GameObject"));
    assert!(rows.iter().any(|row| row.name == "Gate"));
    assert!(rows.iter().any(|row| row.name == "Door"));
}

#[tokio::test]
async fn host_follower_keeps_its_leader_across_movement_and_can_be_released() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let mut hello = b"HELO".to_vec();
    hello.extend(1_u32.to_be_bytes());
    hello.resize(8 + 4 * 38, 0);
    hello[14..18].copy_from_slice(b"Host");
    receive(&ctx, &hello).await;
    receive(&ctx, &entity(31, 113, 9, 0, 1)).await;
    // The host owns the follower. Slot zero is not the "no leader" sentinel.
    let recruited = receive(&ctx, &skill(407, 42, 0)).await.0;
    let event = collect(&recruited).events.remove(0);
    assert!(event.text.contains("Host"));
    assert!(event.objects.contains(&407) && event.objects.contains(&31));
    assert!(event.object_types.contains(&"Follower"));
    // A monster can use a human head sprite. Its signed marker remains -4.
    let moving = receive(&ctx, &entity(407, 113, 10, (-4_i32) as u32, 2))
        .await
        .0;
    let details = (source.inspect)(&*ctx.read().await, 407).unwrap();
    assert_eq!(details["leader_slot"], 0);
    assert_eq!(details["leader_uid"], 31);
    assert_eq!(details["object_type"], "Follower");
    assert!(collect(&moving).events[0].objects.contains(&31));
    assert!(
        (source.list)(&*ctx.read().await)
            .iter()
            .any(|o| o.kind == "Follower" && o.name.contains("Host"))
    );

    let released = receive(&ctx, &skill(407, 42, u32::MAX)).await.0;
    assert_eq!(collect(&released).events[0].kind, "RELEASE");
    let details = (source.inspect)(&*ctx.read().await, 407).unwrap();
    assert_eq!(details["object_type"], "Monster");
    assert!(details.get("leader_slot").is_none());
    assert!(details.get("leader_name").is_none());
}

#[tokio::test]
async fn personal_follower_name_survives_stats_and_ldel_only_releases_it() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let mut lead = b"LEAD".to_vec();
    lead.extend(56_u32.to_be_bytes());
    lead.extend(9_u32.to_be_bytes()); // Skeleton. LEAD uses four bytes for the type.
    lead.extend(b"Bones\0");
    let packet = receive(&ctx, &safe(HOST, 12, &lead)).await.0;
    assert_eq!(collect(&packet).events[0].kind, "RECRUIT");
    assert_eq!(packet.field_bits("packet/name"), Some(104..152));

    let mut stats = b"NPCI".to_vec();
    stats.extend(56_u32.to_be_bytes());
    stats.push(3); // Level.
    stats.extend(20_i16.to_be_bytes());
    stats.extend(35_i16.to_be_bytes());
    stats.push(9); // NPCI packs the type into a single byte.
    receive(&ctx, &stats).await;
    let follower = (source.inspect)(&*ctx.read().await, 56).unwrap();
    assert_eq!(follower["name"], "Bones");
    assert_eq!(follower["object_type"], "Follower");
    assert_eq!(follower["hp"], 20);

    let mut release = b"LDEL".to_vec();
    release.extend(56_u32.to_be_bytes());
    receive(&ctx, &release).await;
    receive(&ctx, &stats).await; // An older stat snapshot can arrive late.
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 56).unwrap()["object_type"],
        "Monster"
    );
}

#[tokio::test]
async fn explicit_ground_item_type_overrides_model_and_survives_new_transforms() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let item = |tick| entity(44, 50, 10, (-5_i32) as u32, tick);
    receive(&ctx, &item(1)).await;
    let first = (source.inspect)(&*ctx.read().await, 44).unwrap();
    assert_eq!(first["object_type"], "Item");
    assert!(first.get("item_type").is_none());
    let mut detail = b"ITMU".to_vec();
    detail.extend(44_u32.to_be_bytes());
    detail.extend(59_u16.to_be_bytes()); // Healing potion.
    detail.extend(1_u16.to_be_bytes()); // Identified.
    detail.extend([3, 0, 2, 0]); // Status, beatitude, count, appearance.
    receive(&ctx, &detail).await;
    receive(&ctx, &item(2)).await;
    let last = (source.inspect)(&*ctx.read().await, 44).unwrap();
    assert_eq!(last["item_type"], 59);
    assert_eq!(last["count"], 2);
    assert_eq!(last["name_source"], "item_type");
    assert!(!last["name"].as_str().unwrap().is_empty());
    assert!(last.get("matching_item_types").is_none());
}

fn reference(tag: &[u8; 4], uid: u32) -> Vec<u8> {
    let mut packet = tag.to_vec();
    packet.extend(uid.to_be_bytes());
    packet
}

#[tokio::test]
async fn vendor_is_an_npc_and_stock_follows_only_the_open_shop() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let vendor = 1461;
    let appearance = receive(&ctx, &entity(vendor, 217, 9, (-4_i32) as u32, 3))
        .await
        .0;
    assert_eq!(
        collect(&appearance).events[0].object_types.as_ref(),
        ["NPC"]
    );
    let mut shop = reference(b"SHOP", vendor);
    shop.push(4); // Potions.
    shop.extend(b"Robin\0");
    let opened = receive(&ctx, &safe(HOST, 51, &shop)).await.0;
    let event = &collect(&opened).events[0];
    assert!(event.text.contains("Robin") && event.text.contains("Potions"));
    let details = (source.inspect)(&*ctx.read().await, vendor.into()).unwrap();
    assert_eq!(details["object_type"], "Vendor");
    assert_eq!(details["object_group"], "NPC");
    assert_eq!(details["shop_type"], 4);
    let mut stock = b"SHPI".to_vec();
    stock.extend(12_u32.to_be_bytes()); // Item type.
    stock.extend([3, (-1_i8) as u8, 2]); // Status, beatitude and stack size.
    stock.extend(77_u32.to_be_bytes()); // Appearance.
    stock.extend([0x33, 4, 5]); // Identified buyback, trade requirement 3, cell (4,5).
    let packet = receive(&ctx, &stock).await.0;
    let row: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(row["beatitude"], -1);
    assert_eq!(row["trading_requirement"], 3);
    assert_eq!(row["buyback"], true);
    assert_eq!(row["vendor_uid"], vendor);
    assert!(
        collect(&packet).events[0]
            .objects
            .contains(&u64::from(vendor))
    );
    receive(&ctx, &reference(b"SHPC", vendor)).await;
    let late = receive(&ctx, &stock).await.0;
    assert!(collect(&late).events[0].objects.is_empty());
}

#[tokio::test]
async fn daedalus_and_assist_shrines_have_distinct_state_fields() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let used = receive(&ctx, &safe(HOST, 81, &reference(b"DAED", 941)))
        .await
        .0;
    let event = &collect(&used).events[0];
    assert!(event.text.contains("Daedalus") && event.objects.contains(&941));
    let cooldown = receive(&ctx, &skill(941, 7, 250)).await.0;
    let fields: Value = serde_json::from_str(&cooldown.content.json).unwrap();
    assert_eq!(fields["cooldown_seconds"], 5.0);
    assert_eq!(cooldown.field_bits("value"), Some(40..72));
    receive(&ctx, &skill(941, 7, 0)).await;
    let state = (source.inspect)(&*ctx.read().await, 941).unwrap();
    assert_eq!(state["object_type"], "DaedalusShrine");
    assert_eq!(state["state"], "ready");
    assert!(state.get("x").is_none());
    receive(&ctx, &reference(b"ASSO", 91)).await;
    let interacting = receive(&ctx, &skill(91, 0, 42)).await.0;
    let event = &collect(&interacting).events[0];
    assert!(event.objects.contains(&42) && event.objects.contains(&91));
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 91).unwrap()["interacting_uid"],
        42
    );
    receive(&ctx, &skill(91, 0, 0)).await;
    assert!(
        (source.inspect)(&*ctx.read().await, 91)
            .unwrap()
            .get("interacting_uid")
            .is_none()
    );
}

#[tokio::test]
async fn walls_are_filterable_by_tile_without_colliding_with_entity_uids() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let tile = |op: &[u8; 4]| {
        let mut bytes = op.to_vec();
        bytes.extend(7_u16.to_be_bytes());
        bytes.extend(12_u16.to_be_bytes());
        bytes
    };
    receive(&ctx, &entity(7, 186, 8, 0, 1)).await;
    let built = receive(&ctx, &tile(b"WALC")).await.0;
    let fields: Value = serde_json::from_str(&built.content.json).unwrap();
    let key = fields["wall_id"].as_u64().unwrap();
    assert!(key > u64::from(u32::MAX));
    assert!(!(source.is_id)("uid", key));
    assert!((source.is_id)("wall_id", key));
    assert!(fields.get("uid").is_none());
    let info = (source.inspect)(&*ctx.read().await, key).unwrap();
    assert_eq!(info["object_group"], "GameObject");
    assert_eq!(info["x"], 120);
    assert_eq!(info["y"], 200);
    let removed = receive(&ctx, &safe(HOST, 31, &tile(b"WACD"))).await.0;
    let event = &collect(&removed).events[0];
    assert_eq!(event.kind, "WALL_DESTROYED");
    assert!(event.objects.contains(&key) && !event.objects.contains(&7));
    assert!(event.text.contains("ceiling"));
    assert!((source.inspect)(&*ctx.read().await, key).is_none());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 7).unwrap()["object_type"],
        "Gate"
    );
}

#[tokio::test]
async fn broken_container_debris_and_released_loot_keep_different_identities() {
    let ctx = context();
    let source = Processors.object_source().unwrap();
    let barrel = 424_u32;
    let loot = 425_u32;
    let mut bar = b"ENHP".to_vec();
    for hp in [0_i16, 15, 2] {
        bar.extend(hp.to_be_bytes());
    }
    bar.extend(barrel.to_be_bytes());
    bar.extend([0; 41]); // Damage flags and two five-word effect masks.
    bar.extend(b"barrel\0");
    receive(&ctx, &bar).await;
    let mut particles = reference(b"SPPE", barrel);
    particles.push(1); // Rock/debris effect.
    particles.extend(187_u16.to_be_bytes()); // Shared wooden fragments.
    particles.extend(300_u32.to_be_bytes()); // Overloaded field, not a UID here.
    particles.extend([0; 8]);
    let burst = receive(&ctx, &particles).await.0;
    let event = &collect(&burst).events[0];
    assert!(
        event.objects.contains(&424)
            && !event.objects.contains(&300)
            && !event.objects.contains(&187)
    );
    let released = receive(&ctx, &reference(b"BREK", loot)).await.0;
    assert!(!collect(&released).events[0].objects.contains(&424));
    let details = (source.inspect)(&*ctx.read().await, 424).unwrap();
    assert_eq!(details["object_type"], "Breakable");
    assert_ne!(details["sprite"], 187);
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 425).unwrap()["object_type"],
        "Loot"
    );
    let end = receive(&ctx, &reference(b"ENTD", barrel)).await.0;
    assert_eq!(collect(&end).events[0].kind, "DESTROYED");
    receive(&ctx, &skill(loot, 18, 1)).await;
    assert!((source.inspect)(&*ctx.read().await, 424).is_none());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 425).unwrap()["object_type"],
        "Item"
    );
}

#[tokio::test]
async fn station_sound_has_a_wide_volume_and_identifies_only_the_current_users_station() {
    for (sfx, expected) in [(775u16, "Cauldron"), (421u16, "Workbench")] {
        let ctx = context();
        let objects = Processors.object_source().unwrap();
        let actor = 11379u32;
        let station = 11735u32;
        receive(&ctx, &entity(actor, 114, 152, 0, 1)).await;
        // The sound is attached to the user. On its own it could come
        // from a portable kit; skill[6] is needed to bind a station.
        let mut sound = b"SNEL".to_vec();
        sound.extend(sfx.to_be_bytes());
        sound.extend(actor.to_be_bytes());
        sound.extend(64_u16.to_be_bytes());
        receive(&ctx, &safe(HOST, 1, &sound)).await;
        assert!((objects.inspect)(&*ctx.read().await, station.into()).is_none());
        receive(&ctx, &safe(HOST, 2, &skill(station, 6, actor))).await;
        let packet = receive(&ctx, &safe(HOST, 3, &sound)).await.0;
        assert_eq!(packet.field_bits("packet/volume"), Some(88..104));
        let event = collect(&packet).events.remove(0);
        assert!(event.text.contains(expected) && event.objects.contains(&u64::from(station)));
        let info = (objects.inspect)(&*ctx.read().await, station.into()).unwrap();
        assert_eq!(info["object_type"], expected);
        assert_eq!(info["interacting_uid"], actor);
        assert!(
            info.get("x").is_none(),
            "the sound locates its user, not the station"
        );
        receive(&ctx, &safe(HOST, 4, &skill(station, 6, 0))).await;
        let info = (objects.inspect)(&*ctx.read().await, station.into()).unwrap();
        assert_eq!(info["state"], "available");
        assert!(info.get("interacting_uid").is_none());
    }
}
