use super::{fixtures::*, opcodes::Opcode as Op, *};
use crate::client::SharedContext;
use anyhow::Result;
use serde_json::Value;

async fn context() -> Result<SharedContext> {
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    Ok(ctx)
}

async fn feed(ctx: &SharedContext, mut wire: Vec<u8>) -> Result<(Packet, Value, Vec<Activity>)> {
    let mut packet = NecessePlugin::default()
        .get_reader()
        .read(&mut wire, &*ctx.read().await)?;
    for mut processor in Processors.get_processors() {
        let result = processor.process(&mut packet, ctx.clone()).await?;
        assert!(
            result
                .into_iter()
                .flatten()
                .all(|out| !matches!(out, HandlerOutput::Packets(_)))
        );
    }
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert!(data.get("opcode").is_none());
    assert!(packet.content.body.len() + 2 == wire.len());
    let events = (Processors.activity_source().unwrap())(&packet).events;
    for event in &events {
        if packet.content.body.is_empty() {
            continue;
        }
        assert!(data.pointer(&format!("/{}", event.path)).is_some());
        assert!(packet.field_bits(&event.path).is_some(), "{}", event.path);
    }
    Ok((packet, data, events))
}

#[tokio::test]
async fn late_name_and_hits_share_the_correct_identity_and_wire_ranges() -> Result<()> {
    let ctx = context().await?;
    let (packet, moved, events) = feed(&ctx, movement(0, -2.)).await?;
    assert_eq!(packet.field_bits("position/x"), Some(56..88));
    let player = moved["object_id"].as_u64().unwrap();
    assert_eq!(events[0].objects, [player]);
    let (_, named, _) = feed(&ctx, appearance(0, "Ada")).await?;
    assert_eq!(named["object_id"], player);
    let (_, cow, _) = feed(&ctx, mob(-62)).await?;
    let id = cow["object_id"].as_u64().unwrap();
    let (packet, observed, events) = feed(&ctx, hit(-62, 0)).await?;
    assert_eq!(observed["health_before"], 45);
    assert_eq!(observed["estimated_health"], 34);
    assert_eq!(events[0].objects, [id, player]);
    assert_eq!(events[0].path, "hit/damage");
    assert_eq!(packet.field_bits("hit/damage"), Some(232..264));
    let source = Processors.object_source().unwrap();
    {
        let c = ctx.read().await;
        assert_eq!((source.inspect)(&c, player).unwrap()["name"], "Ada");
        let cow = (source.inspect)(&c, id).unwrap();
        assert_eq!(cow["health"], 34);
        assert_eq!(cow["max_health"], 50);
        assert_eq!(cow["name"], "cow");
    }
    feed(&ctx, disconnect(0)).await?;
    assert!((source.inspect)(&*ctx.read().await, player).is_none());
    Ok(())
}

#[tokio::test]
async fn ping_is_technical_and_uses_big_endian_fields() -> Result<()> {
    let ctx = context().await?;
    let (_, data, events) = feed(&ctx, vec![0, 2, 0, 0, 1, 0]).await?;
    assert_eq!(data["response_key"], 256);
    assert!(events.is_empty());
    Ok(())
}

#[tokio::test]
async fn region_snapshot_layer_replacement_and_tile_deltas_remain_distinct() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    feed(&ctx, level("room", 17, 17)).await?;
    let (p, v, events) = feed(&ctx, edge_region(true)).await?;
    let tree = &v["data"]["base"][0];
    assert_eq!(tree["block"], "oaktree");
    assert_eq!(tree["tile_x"], 16);
    assert_eq!(tree["tile_y"], 16);
    assert_eq!(v["data"]["tile_ids"][0], 3);
    assert_eq!(events[0].kind, "Region snapshot");
    assert_eq!(events[1].kind, "Region contents");
    assert!(events[1].object_only);
    assert_eq!(p.field_bits("data/base/0/block_id"), Some(168..184));
    assert_eq!(p.field_bits("data/base/0/object_id"), Some(168..184));
    let tree = tree["object_id"].as_u64().unwrap();
    let mut broken = edge_region(false);
    broken.pop();
    assert!(feed(&ctx, broken).await.is_err());
    assert!((source.inspect)(&*ctx.read().await, tree).is_some());
    let mut tile = at(Op::CHANGE_TILE, "room", 16, 16);
    tile.extend([0, 1, 1]);
    let (_, changed, events) = feed(&ctx, tile).await?;
    assert_eq!(events[0].kind, "Tile changed");
    assert_ne!(changed["object_id"], tree);
    let tile_id = changed["object_id"].as_u64().unwrap();
    assert_eq!(changed["previous_tile_id"], 3);
    assert_eq!(changed["previous_tile"], catalog::TILE[3]);
    let mut batch = at(Op::CHANGE_OBJECTS, "room", 16, 16);
    batch.extend([0, 5, 0, 0, 0, 0, 0, 0]); // spruce replaces oak
    batch.extend([0; 5]); // rotations and flags
    let (p, changed, events) = feed(&ctx, batch).await?;
    let id = changed["layers"][0]["object_id"].as_u64().unwrap();
    assert_eq!(changed["layers"][0]["block"], "sprucetree");
    assert_ne!(id, tree);
    assert!(source.mentions(&changed, tree));
    assert_eq!(p.field_bits(&events[0].path), Some(96..112));
    assert!((source.inspect)(&*ctx.read().await, tree).is_none());
    assert!((source.inspect)(&*ctx.read().await, id).is_some());
    let (packet, refresh, events) = feed(&ctx, edge_region(false)).await?;
    assert_eq!(refresh["observed_tiles"][0]["object_id"], tile_id);
    let sample = events
        .iter()
        .find(|e| e.objects.contains(&tile_id))
        .unwrap();
    assert!(sample.object_only);
    assert_eq!(packet.field_bits(&sample.path), Some(144..160));
    assert_eq!(
        (source.inspect)(&*ctx.read().await, tile_id).unwrap()["tile_id"],
        3
    );
    assert!(source.mentions(&refresh, id));
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    Ok(())
}

#[tokio::test]
async fn only_the_local_level_change_clears_the_world_and_rejects_late_datagrams() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    feed(&ctx, approved(0)).await?;
    feed(&ctx, level("surface", 0, 0)).await?;
    feed(&ctx, appearance(1, "Visitor")).await?;
    let (_, v, _) = feed(&ctx, mob(404)).await?;
    let id = v["object_id"].as_u64().unwrap();
    feed(&ctx, change_level(1, "cave")).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_some());
    let (_, change, _) = feed(&ctx, change_level(0, "cave")).await?;
    assert!(source.mentions(&change, id));
    assert!((source.list)(&*ctx.read().await).is_empty());
    for stale in [mob(404), movement(0, -12.), level("surface", 0, 0)] {
        let (_, v, events) = feed(&ctx, stale).await?;
        assert_eq!(v["outside_view"], true);
        assert!(events.is_empty());
    }
    feed(&ctx, level("cave", 0, 0)).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn pickup_stacks_do_not_collide_with_mob_ids_or_vanish_on_a_partial_pickup() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    let uid = -954i32;
    let (_, actor, _) = feed(&ctx, mob(uid)).await?;
    let (packet, drop, events) = feed(&ctx, drop_coins(uid, 42)).await?;
    let id = drop["object_id"].as_u64().unwrap();
    assert_eq!(drop["object_name"], "coin");
    assert_ne!(actor["object_id"], id);
    assert_eq!(events[0].path, "spawn/stack/item_id");
    assert_eq!(packet.field_bits("object_id"), Some(80..112));
    let mut pickup = Op::PICKUP_ITEM_ENTITY_PICKUP.to_be_bytes().to_vec();
    pickup.extend(uid.to_be_bytes());
    pickup.push(0); // target slot
    pickup.extend(coins(17));
    let (_, v, _) = feed(&ctx, pickup).await?;
    assert_eq!(v["remaining_amount"], 25);
    assert_eq!(
        (source.inspect)(&*ctx.read().await, id).unwrap()["stack"]["amount"],
        25
    );
    let mut removed = Op::REMOVE_PICKUP_ENTITY.to_be_bytes().to_vec();
    removed.extend(uid.to_be_bytes());
    let (_, deleted, events) = feed(&ctx, removed).await?;
    assert_eq!(deleted["object_id"], id);
    assert!(matches!(
        events[0].transition,
        ActivityTransition::Destroyed
    ));
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    assert_eq!((source.list)(&*ctx.read().await).len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_early_hit_is_linked_to_the_projectile_and_range_expiry_uses_game_time() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    feed(&ctx, mob(812)).await?;
    let (_, hit, events) = feed(&ctx, hit(812, -4000)).await?;
    let (_, spawn, _) = feed(&ctx, arrow(-4000)).await?;
    let id = spawn["object_id"].as_u64().unwrap();
    assert_eq!(hit["attacker"]["object_id"], id);
    assert!(events[0].objects.contains(&id));
    feed(&ctx, clock(1000)).await?;
    feed(&ctx, clock(2999)).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_some());
    let (_, expired, events) = feed(&ctx, clock(3000)).await?;
    assert!(source.mentions(&expired, id));
    assert!(events.iter().all(|e| e.object_only));
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    Ok(())
}

#[test]
fn vanilla_incoming_types_reach_one_decoder_before_the_observer() -> Result<()> {
    // Core desktop registry: 207 client handlers plus server discovery.
    let mut processors = Processors.get_processors();
    let mut observer = processors.pop().unwrap();
    let ctx = CtxMap::new();
    let mut count = 0;
    for op in Op::SERVER_STATUS..=Op::STEAM_INVITE {
        let name = Op::get_opcode_name(op).unwrap();
        let code = PacketOpcode::from(op);
        let mut handlers = 0;
        for processor in &mut processors {
            handlers += processor.get_handlers(&code, &ctx)?.len();
        }
        assert!(handlers <= 1, "multiple decoders for {name}");
        count += handlers;
        if handlers > 0 {
            assert_eq!(observer.get_handlers(&code, &ctx)?.len(), 1, "{name}");
        }
    }
    assert_eq!(count, 208);
    for code in [
        Op::CONNECT_REQUEST,
        Op::UPDATE_SESSION,
        Op::SELECTED_CHARACTER,
        u16::MAX,
    ] {
        for processor in &mut processors {
            assert!(processor.get_handlers(&code.into(), &ctx)?.is_empty());
        }
    }
    assert!(observer.get_handlers(&u16::MAX.into(), &ctx)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn version_rejection_is_terminal_and_server_stop_is_retryable() -> Result<()> {
    let ctx = context().await?;
    // The local 1.4.1 server answered an incompatible hello with ff 0a
    // followed by a zero-length detail packet.
    let (_, msg, events) = feed(&ctx, vec![0, 5, 255, 10, 0, 0, 0, 0]).await?;
    assert_eq!(msg["reason"], "Wrong game version (expected Necesse 1.4.1)");
    assert!(events.is_empty());
    let plugin = NecessePlugin::default();
    assert!(matches!(
        plugin.recovery_action(&DisconnectReason::Protocol(10), 1),
        RecoveryAction::Stop
    ));
    assert!(matches!(
        plugin.recovery_action(&DisconnectReason::Protocol(4), 1),
        RecoveryAction::Retry
    ));
    Ok(())
}

#[tokio::test]
async fn sync_flags_and_death_keep_the_player_in_the_same_slot() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    feed(&ctx, approved(0)).await?;
    let (_, player, _) = feed(&ctx, appearance(0, "Ada")).await?;
    let id = player["object_id"].as_u64().unwrap();
    // Self includes an open-container flag before team-position and relationship.
    let mut sync = Op::PLAYER_SYNC.to_be_bytes().to_vec();
    sync.extend([0, 0b11011001, 255, 255, 255, 255]);
    sync.extend(1234i32.to_be_bytes());
    sync.extend([0x45; 8]);
    let mut expected = sync.clone();
    expected[12..].fill(0);
    decode::redact(&mut sync[2..], |d| player::player_sync::read(d, Some(0)));
    assert_eq!(sync, expected);
    let (p, v, _) = feed(&ctx, sync).await?;
    assert_eq!(v["container_seed"], 1234);
    assert_eq!(v["player_partner"], true);
    assert_eq!(p.field_bits("partner_redacted"), Some(80..144));
    // For another player the same bit announces position instead.
    let mut other = Op::PLAYER_SYNC.to_be_bytes().to_vec();
    other.extend([1, 0b00011001, 0, 0, 0, 1]);
    other.extend((-640i32).to_be_bytes());
    other.extend(123i32.to_be_bytes());
    other.push(3);
    let (_, v, _) = feed(&ctx, other).await?;
    assert_eq!(v["position"]["x"], -640);
    assert_eq!(v["direction"], 3);
    assert!(v.get("container_seed").is_none());
    let mut die = Op::PLAYER_DIE.to_be_bytes().to_vec();
    die.push(0);
    die.extend(3000i32.to_be_bytes());
    feed(&ctx, die).await?;
    let mut death = Op::DEATH.to_be_bytes().to_vec();
    death.extend([0; 12]);
    death.push(1);
    let (_, v, _) = feed(&ctx, death).await?;
    assert_eq!(v["object_id"], id);
    let state = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(state["dead"], true);
    assert_eq!(state["name"], "Ada");
    assert_eq!(state["health"], 0);
    Ok(())
}

#[test]
fn pickup_redaction_keeps_the_stack_and_optional_target_in_place() {
    let mut wire = drop_coins(-42, 73);
    let body = &mut wire[2..];
    let expected = body.to_vec();
    body[30..38].fill(0xa6); // reserved account
    body[64..72].fill(0xb7); // owner of a death drop
    decode::redact(body, item::spawn_pickup_entity::read);
    assert_eq!(body, expected);
    // A nonzero target inserts one more byte before the owner.
    let mut target = expected;
    target[54] = 1;
    target.insert(55, 2);
    let size = (target.len() - 10) as u32;
    target[6..10].copy_from_slice(&size.to_be_bytes());
    let mut actual = target.clone();
    actual[65..73].fill(0xb7);
    decode::redact(&mut actual, item::spawn_pickup_entity::read);
    assert_eq!(actual, target);
    let mut pickup = vec![0, 0, 0, 7, 2];
    let mut stack = coins(73);
    stack[6] = 0b101; // locked and dropped on death
    pickup.extend(stack);
    pickup.extend([0x5a; 8]);
    pickup.extend([0, 1, 0, 3]);
    let mut expected = pickup.clone();
    expected[18..26].fill(0);
    decode::redact(&mut pickup, item::pickup_item_entity_pickup::read);
    assert_eq!(pickup, expected);
}

#[tokio::test]
async fn clearing_recovered_damage_preserves_both_tile_and_tree() -> Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    feed(&ctx, level("room", 17, 17)).await?;
    let (_, v, _) = feed(&ctx, edge_region(true)).await?;
    let tree = v["data"]["base"][0]["object_id"].as_u64().unwrap();
    let mut damage = at(Op::DAMAGED_TILE_ENTITY, "room", 16, 16);
    let mut amounts = vec![0, 12, 0, 9, 0]; // tile, base layer, no decorations
    amounts.extend(500i64.to_be_bytes());
    content(&mut damage, &amounts);
    let (_, v, events) = feed(&ctx, damage).await?;
    let tile = v["object_id"].as_u64().unwrap();
    assert_eq!(events[0].objects, [tile, tree]);
    assert_eq!(
        (source.inspect)(&*ctx.read().await, tree).unwrap()["total_damage"],
        9
    );
    let mut recovered = Op::DAMAGED_TILE_REMOVED.to_be_bytes().to_vec();
    recovered.extend(16i32.to_be_bytes().repeat(2));
    let (_, v, events) = feed(&ctx, recovered).await?;
    assert_eq!(events[0].objects, [tile, tree]);
    assert_eq!(events[0].kind, "Damage cleared");
    assert!(v.get("transition").is_none());
    for id in [tree, tile] {
        assert_eq!(
            (source.inspect)(&*ctx.read().await, id).unwrap()["total_damage"],
            0
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_settler_uses_its_name_and_keeps_account_fields_out_of_history() -> Result<()> {
    let ctx = context().await?;
    let owner = 0x5a5a5a5a5a5a5a5a;
    let mut wire = settler(416, owner);
    decode::redact(&mut wire[2..], mob::spawn_mob::read);
    assert_eq!(wire, settler(416, 0));
    let (p, v, events) = feed(&ctx, wire).await?;
    let id = v["object_id"].as_u64().unwrap();
    assert_eq!(v["object_name"], "Finn");
    assert_eq!(v["mob"], "elderhuman");
    assert_eq!(v["spawn"]["quality_of_life"], 10);
    assert!(v["spawn"].get("remaining_bytes").is_none());
    assert!(events[0].text.contains("Finn"));
    assert!(p.field_bits("spawn/name").is_some());
    let mut wire = Op::MOB_NETWORK_FIELDS.to_be_bytes().to_vec();
    wire.extend(level::types::java_hash("surface").to_be_bytes());
    wire.extend(416i32.to_be_bytes());
    let mut fields = vec![0, 2, 0, 6]; // two updates, owner then team
    fields.extend(owner.to_be_bytes());
    fields.extend(5u16.to_be_bytes());
    fields.extend(8i32.to_be_bytes());
    content(&mut wire, &fields);
    let state = ctx.read().await;
    decode::redact(&mut wire[2..], |d| mob::network_fields::read(d, &state));
    drop(state);
    assert!(!wire.windows(8).any(|s| s == owner.to_be_bytes()));
    let (_, v, _) = feed(&ctx, wire).await?;
    assert_eq!(v["fields"]["team"], 8);
    let source = Processors.object_source().unwrap();
    let state = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(state["team"], 8);
    assert_eq!(state["name"], "Finn");
    Ok(())
}

#[tokio::test]
async fn character_stats_resume_after_membership_bits_and_a_full_story() -> Result<()> {
    let ctx = context().await?;
    let mut wire = Op::CHARACTER_STATS_UPDATE.to_be_bytes().to_vec();
    wire.extend([0, 31, 0, 1, 0, 4, 1]); // biome 4 added
    wire.extend([0, 32, 0, 1, 0, 9]); // journal entry 9 removed, shares the flags byte
    wire.extend([0, 0, 0, 0, 0, 66, 127, 255]); // time played and end marker
    let (p, v, _) = feed(&ctx, wire).await?;
    assert_eq!(v["biomes_known"][0]["present"], true);
    assert_eq!(v["discovered_journal_entries"][0]["present"], false);
    assert_eq!(v["time_played"], 66);
    assert_eq!(
        p.field_bits("discovered_journal_entries/0/present"),
        Some(49..50)
    );
    let mut full = Op::PLAYER_STATS.to_be_bytes().to_vec();
    full.extend([0; 150]); // counters, empty lists, incursion totals and GND data
    full.extend([0; 9]); // unchanged story flags and dash progress
    let (_, v, _) = feed(&ctx, full).await?;
    assert_eq!(v["story"]["objectives"].as_array().unwrap().len(), 23);
    assert_eq!(v["force_update"], false);
    assert!(v.get("remaining_bytes").is_none());
    Ok(())
}

#[tokio::test]
async fn a_fleeing_cardinal_keeps_the_critters_running_bit_separate_from_mana() -> Result<()> {
    let ctx = context().await?;
    let mut wire = Op::SPAWN_MOB.to_be_bytes().to_vec();
    wire.extend(level::types::java_hash("surface").to_be_bytes());
    wire.extend(32u16.to_be_bytes()); // cardinalbird
    let mut body = Vec::new();
    for n in [900i32, 10, 10, 0] {
        body.extend(n.to_be_bytes());
    }
    body.extend([0; 12]); // resilience
    body.push(0x21); // direction 1, running, no mana
    body.extend([0; 16]); // position
    body.extend(0i16.to_be_bytes()); // constant movement
    for f in [1.0f32, 0.0, 62.5] {
        body.extend(f.to_be_bytes());
    }
    body.extend([0; 11]); // continuation flags, combat time and empty buffs
    content(&mut wire, &body);
    let (p, v, _) = feed(&ctx, wire).await?;
    assert_eq!(v["spawn"]["running"], true);
    assert_eq!(v["spawn"]["uses_mana"], false);
    assert_eq!(v["spawn"]["flight_height"], 62.5);
    assert_eq!(p.field_bits("spawn/running"), Some(309..310));
    assert!(v["spawn"].get("remaining_bytes").is_none());
    Ok(())
}
