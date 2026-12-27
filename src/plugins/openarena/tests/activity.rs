use super::super::{Processors, labels};
use super::*;

#[tokio::test]
async fn pickup_links_one_nearby_item_and_respawn_replaces_appearance() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        snapshot(1, 0, 0, |w| {
            entity_delta(w, 0, &[(1, 10, 0), (11, 1, 8)]);
            entity_delta(w, 111, &[(1, 15, 0), (11, 2, 8), (29, 13, 8)]);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 1, 0, |w| {
            entity_delta(w, 0, &[(9, 19, 10), (13, 13, 8)]);
            w.bits(111, 10);
            w.bits(1, 1); // remove
        }),
    )
    .await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "ITEM_PICKUP");
    assert_eq!(events[0].objects, [0, 111]);
    assert!(events[0].text.contains("Lightning Gun #111"));
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["snapshot"]["entities"][0]["matched_item_id"], 111);
    let rows = &json["snapshot"]["entities"];
    assert_eq!(rows[0]["item_description"], rows[1]["description"]);
    assert!(
        rows[0]["item_description"]
            .as_str()
            .unwrap()
            .contains("100")
    );
    assert!(events[0].details.contains(&("Pickup", "item_description")));
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/0/item_description")
    );
    assert!(world::source().mentions(&json["snapshot"]["entities"][0], 111));
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/0/matched_item_id")
    );
    let (packet, _, _) = decode(
        &ctx,
        snapshot(3, 1, 0, |w| {
            entity_delta(w, 111, &[(1, 15, 0), (9, 40, 10), (11, 2, 8), (29, 13, 8)]);
        }),
    )
    .await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "ITEM_RESPAWN");
    assert_eq!(events[0].text, "Lightning Gun #111");
    assert_eq!(events[0].objects, [111]);
    Ok(())
}

#[tokio::test]
async fn ambiguous_or_distant_item_removals_do_not_imply_a_pickup_id() -> Result<()> {
    for positions in [vec![15, 20], vec![800]] {
        let ctx = in_game();
        handle(
            &ctx,
            snapshot(1, 0, 0, |w| {
                entity_delta(w, 0, &[(1, 10, 0), (11, 1, 8)]);
                for (i, &x) in positions.iter().enumerate() {
                    entity_delta(w, 111 + i as u32, &[(1, x, 0), (11, 2, 8), (29, 13, 8)]);
                }
            }),
        )
        .await?;
        let (packet, _, _) = decode(
            &ctx,
            snapshot(2, 1, 0, |w| {
                entity_delta(w, 0, &[(9, 19, 10), (13, 13, 8)]);
                for i in 0..positions.len() {
                    w.bits(111 + i as u32, 10);
                    w.bits(1, 1);
                }
            }),
        )
        .await?;
        let events = activities(&packet);
        assert_eq!(events.len(), positions.len() + 1);
        assert_eq!(events[0].objects, [0]);
        assert_eq!(events[1].kind, "ITEM_LEFT_VIEW");
        assert_eq!(events[1].text, "Lightning Gun #111");
    }
    Ok(())
}

fn activities(packet: &Packet) -> Vec<Activity> {
    let events = Processors.activity_source().unwrap()(packet).events;
    for event in &events {
        assert!(
            packet.metadata.offsets_info.contains_key(&event.path),
            "{}",
            event.path
        );
    }
    events
}

#[tokio::test]
async fn openarena_stats_keep_weapon_mask_armor_and_ammo_in_their_own_slots() -> Result<()> {
    let ctx = in_game();
    let packet = message(1, |w| {
        w.bits(7, 8); // snapshot
        w.bits(50, 32);
        for _ in 0..4 {
            w.bits(0, 8); // full frame, flags, area mask size, scalar fields
        }
        w.bits(1, 1);
        w.bits(1, 1);
        w.bits(0x99, 16); // health, weapons, armor, max health
        for n in [125, 6, 25, 100] {
            w.bits(n, 16);
        }
        w.bits(0, 1); // persistent
        w.bits(1, 1); // ammo
        w.bits(6, 16);
        w.bits(0xffff, 16);
        w.bits(100, 16);
        w.bits(0, 1); // powerups
        w.bits(1023, 10);
    });
    let (json, _, _) = handle(&ctx, packet).await?;
    let me = &json["snapshot"]["player"];
    assert_eq!(me["stats"]["weapons"], "0x06: GAUNTLET | MACHINE_GUN");
    assert_eq!(me["stats"]["armor"], 25);
    assert_eq!(me["stats"]["max_health"], 100);
    assert!(me["stats"].get("persistent_powerup").is_none());
    assert_eq!(me["ammo"]["gauntlet"], "UNLIMITED");
    assert_eq!(me["ammo"]["machine_gun"], 100);
    let mut game = GameState::default();
    game.update(20, "baseq3-1")?;
    assert_eq!(labels::stat("stats", 2, game.baseq3(71)), "weapons");
    game.update(20, "baseoa-1")?;
    assert_eq!(
        labels::stat("stats", 2, game.baseq3(68)),
        "persistent_powerup"
    );
    Ok(())
}

#[tokio::test]
async fn repeated_pickups_use_the_event_counter_and_inherit_the_item_not_its_bytes() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 544 "n\Angel\t\0""#)),
    )
    .await?;
    let first = snapshot(2, 0, 0, |w| {
        entity_delta(
            w,
            0,
            &[
                (9, 19, 10),
                (11, 1, 8),
                (12, 11, 8),
                (13, 13, 8),
                (14, 150, 8),
                (27, 4200463, 24),
            ],
        );
    });
    let (packet, _, _) = decode(&ctx, first).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let row = &json["snapshot"]["entities"][0];
    assert_eq!(row["item_name"], "Lightning Gun");
    assert_eq!(row["event_counter"], 0);
    assert_eq!(row["torso_animation"], "TORSO_STAND");
    assert_eq!(row["torso_animation_toggle"], false);
    assert_eq!(row["legs_animation"], "LEGS_IDLE");
    assert_eq!(row["legs_animation_toggle"], true);
    assert_eq!(row["solid_bounds"], "BOX (X/Y ±15, Z -24..32)");
    for (field, alias) in [("event_parameter", "item_name"), ("solid", "solid_bounds")] {
        assert_eq!(
            packet.field_bits(&format!("snapshot/entities/0/{field}")),
            packet.field_bits(&format!("snapshot/entities/0/{alias}"))
        );
    }
    for (field, width, raw) in [
        ("torso_animation", 7, 11),
        ("torso_animation_toggle", 1, 0),
        ("legs_animation", 7, 22),
        ("legs_animation_toggle", 1, 1),
        ("event", 8, 19),
        ("event_counter", 2, 0),
    ] {
        let path = format!("snapshot/entities/0/{field}");
        assert_eq!(packet.field_bits(&path).unwrap().len(), width);
        assert_eq!(field_value(&packet, &path), raw);
    }
    let repeat = |seq, distance| {
        snapshot(seq, distance, 0, |w| {
            entity_delta(w, 0, &[(9, 0x113, 10)]);
        })
    };
    let (packet, _, _) = decode(&ctx, repeat(3, 1)).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "ITEM_PICKUP");
    assert_eq!(events[0].text, "Angel · Lightning Gun");
    assert_eq!(events[0].objects, [0]);
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/0/item_name")
    );
    let player = (world::source().inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(player["event"], "ITEM_PICKUP · Lightning Gun");
    assert_eq!(player["event_counter"], 1);

    // Re-sending the same event against an older delta base is not a new pickup.
    let (packet, _, _) = decode(&ctx, repeat(4, 2)).await?;
    assert!(activities(&packet).is_empty());
    // A movement-only delta must not display the last pickup as its own.
    let (update, _, _) = handle(
        &ctx,
        snapshot(5, 1, 0, |w| entity_delta(w, 0, &[(1, 90, 0)])),
    )
    .await?;
    assert!(update["snapshot"]["entities"][0].get("item_name").is_none());
    let player = (world::source().inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(player["event"], "ITEM_PICKUP · Lightning Gun");
    let (packet, _, _) = decode(&ctx, repeat(6, 6)).await?;
    assert!(activities(&packet).is_empty());
    let (packet, _, _) = decode(
        &ctx,
        snapshot(7, 3, 0, |w| entity_delta(w, 0, &[(9, 0, 10)])),
    )
    .await?;
    assert!(activities(&packet).is_empty());
    let player = (world::source().inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(player["event"], "NONE");
    assert!(player.get("item_name").is_none());
    Ok(())
}

#[tokio::test]
async fn player_transitions_do_not_repeat_for_a_full_snapshot() -> Result<()> {
    let ctx = in_game();
    let frame = |seq, speed, weapon| {
        snapshot(seq, 0, 0, |w| {
            entity_delta(w, 0, &[(3, speed, 0), (11, 1, 8), (19, weapon, 8)]);
        })
    };
    let (packet, _, _) = decode(&ctx, frame(1, 0, 2)).await?;
    assert_eq!(activities(&packet)[0].kind, "APPEARED");
    let (packet, _, _) = decode(&ctx, frame(2, 13, 6)).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "MOVEMENT");
    assert!(events[0].text.ends_with("Moving"));
    assert_eq!(events[1].kind, "WEAPON_CHANGE");
    let (packet, _, _) = decode(&ctx, frame(3, 13, 6)).await?;
    assert!(activities(&packet).is_empty());
    let (packet, _, _) = decode(&ctx, frame(4, 0, 6)).await?;
    assert!(activities(&packet)[0].text.ends_with("Standing"));
    Ok(())
}

#[tokio::test]
async fn obituary_supersedes_the_matching_death_flag_only_in_its_own_frame() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        snapshot(1, 0, 0, |w| {
            for id in [0, 2] {
                entity_delta(w, id, &[(11, 1, 8)]);
            }
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 1, 0, |w| {
            for id in [0, 2] {
                entity_delta(w, id, &[(17, 1, 19)]); // EF_DEAD
            }
            entity_delta(w, 82, &[(11, 73, 8), (13, 7, 8), (18, 2, 10)]);
        }),
    )
    .await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "DIED");
    assert_eq!(events[0].objects, [0]);
    assert_eq!(events[1].kind, "OBITUARY");
    assert_eq!(events[1].objects, [82, 2, 0]);
    Ok(())
}

#[tokio::test]
async fn chat_retransmits_team_updates_and_player_departures() -> Result<()> {
    let ctx = in_game();
    let packet = message(1, |w| {
        server_command(w, 1, r#"cs 544 "n\^1Angel\t\0""#);
        server_command(w, 2, r#"cs 544 "n\^1Angel\t\1""#);
        server_command(w, 3, r#"chat "^1Angel^7: hi""#);
        server_command(w, 3, r#"chat "^1Angel^7: hi""#);
        server_command(w, 4, r#"cs 544 """#);
        server_command(w, 5, "map_restart");
    });
    let (packet, _, _) = decode(&ctx, packet).await?;
    let events = activities(&packet);
    assert_eq!(
        events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        ["PLAYER_JOINED", "CHAT", "PLAYER_LEFT", "MAP_RESTART"]
    );
    assert_eq!(events[0].objects, [0]);
    assert_eq!(events[1].text, "Angel: hi");
    for (path, text) in [
        ("commands/0/config/client_id", "544"),
        ("commands/0/config/name", "^1Angel"),
        ("commands/0/config/team", "0"),
        ("commands/1/config/team", "1"),
        ("commands/2/command", "chat"),
        ("commands/2/message", "^1Angel^7: hi"),
        ("commands/5/command", "map_restart"),
    ] {
        assert_eq!(field_bytes(&packet, path), text.as_bytes(), "{path}");
    }
    assert_eq!(events[2].text, "Angel");
    assert_eq!(events[2].objects, [0]);
    Ok(())
}

#[tokio::test]
async fn player_event_slots_wrap_and_can_repeat_without_new_parameter_bytes() -> Result<()> {
    let ctx = in_game();
    handle(&ctx, snapshot(1, 0, 0, |_| {})).await?;
    let frame = |seq: u32, counter, send_slots| {
        message(seq, |w| {
            w.bits(7, 8);
            w.bits(seq * 50, 32);
            w.bits(1, 8);
            w.bits(0, 8);
            w.bits(0, 8);
            let count = if send_slots { 40 } else { 14 };
            w.bits(count, 8);
            for field in 0..count {
                let (value, bits) = match field {
                    13 => (counter, 16),
                    16 | 18 => (19, 8), // EV_ITEM_PICKUP
                    38 => (13, 8),
                    39 => (12, 8),
                    _ => {
                        w.bits(0, 1);
                        continue;
                    }
                };
                w.bits(1, 1);
                w.bits(value, bits);
            }
            w.bits(0, 1);
            w.bits(1023, 10);
        })
    };
    let (packet, _, _) = decode(&ctx, frame(2, 2, true)).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].text, "Observer · Lightning Gun");
    assert_eq!(events[1].text, "Observer · Rocket Launcher");
    let (packet, _, _) = decode(&ctx, frame(3, 3, false)).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].text, "Observer · Lightning Gun");
    assert_eq!(events[0].path, "snapshot/player/event_sequence");
    let (packet, _, _) = decode(&ctx, frame(4, 3, false)).await?;
    assert!(activities(&packet).is_empty());
    Ok(())
}

#[tokio::test]
async fn teleport_effects_show_the_player_and_point_without_assuming_a_portal_id() -> Result<()> {
    let ctx = in_game();
    let (packet, _, _) = decode(
        &ctx,
        snapshot(1, 0, 0, |w| {
            // ET_EVENTS + EV_PLAYER_TELEPORT_OUT / IN, clientNum = 1.
            entity_delta(w, 150, &[(1, 50, 0), (11, 13 + 43, 8), (20, 1, 8)]);
            entity_delta(w, 151, &[(1, 90, 0), (11, 13 + 42, 8), (20, 1, 8)]);
            entity_delta(w, 152, &[(11, 13 + 13, 8), (18, 1, 10)]);
        }),
    )
    .await?;
    let events = activities(&packet);
    assert_eq!(events[0].kind, "TELEPORT_OUT");
    assert_eq!(events[0].objects, [150, 1]);
    assert_eq!(events[0].text, "Observer · (50, 0, 0)");
    assert_eq!(events[1].kind, "TELEPORT_IN");
    assert_eq!(events[1].text, "Observer · (90, 0, 0)");
    assert_eq!(events[2].kind, "JUMP_PAD");
    assert_eq!(events[2].objects, [152, 1]);
    let offsets = &packet.metadata.offsets_info;
    assert_eq!(
        offsets["snapshot/entities/0/actor_id"].offset,
        offsets["snapshot/entities/0/client_id"].offset
    );
    Ok(())
}

#[tokio::test]
async fn overlapping_pickups_do_not_claim_an_ambiguous_item_for_one_player() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        snapshot(1, 0, 0, |w| {
            entity_delta(w, 0, &[(1, 40, 0), (11, 1, 8)]);
            entity_delta(w, 2, &[(1, 10, 0), (11, 1, 8)]);
            entity_delta(w, 110, &[(1, 10, 0), (11, 2, 8), (29, 13, 8)]);
            entity_delta(w, 111, &[(1, 75, 0), (11, 2, 8), (29, 13, 8)]);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 1, 0, |w| {
            for player in [0, 2] {
                entity_delta(w, player, &[(9, 19, 10), (13, 13, 8)]);
            }
            for item in [110, 111] {
                w.bits(item, 10);
                w.bits(1, 1);
            }
        }),
    )
    .await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 4);
    assert_eq!(events[0].objects, [0]);
    assert_eq!(events[1].objects, [2]);
    assert!(!packet.content.json.contains("matched_item_id"));
    assert!(!packet.content.json.contains("item_description"));
    Ok(())
}

#[tokio::test]
async fn remote_player_movement_uses_animation_and_keeps_real_ground_offsets() -> Result<()> {
    let ctx = in_game();
    let source = world::source();
    for (i, (animation, ground, expected)) in [
        (22, 1022, "Standing"),
        (14, 1022, "Walking"),
        (15, 1022, "Running"),
        (143, 1022, "Running"), // ANIM_TOGGLEBIT only
        (18, 1023, "Jumping"),
        (21, 1022, "Landing"),
        (23, 1022, "Crouching"),
        (13, 1022, "Crouch walking"),
        (32, 1022, "Crouch walking"),
        (33, 1022, "Walking"),
        (17, 1023, "Swimming"),
        (22, 81, "Standing"),
    ]
    .into_iter()
    .enumerate()
    {
        let (packet, _, _) = decode(
            &ctx,
            snapshot(i as u32 + 1, 0, 0, |w| {
                let mut fields = vec![(11, 1, 8), (14, animation, 8), (15, ground, 10)];
                if animation == 18 {
                    fields.push((9, 14, 10)); // EV_JUMP and LEGS_JUMP describe the same jump.
                }
                entity_delta(w, 0, &fields);
                if ground == 81 {
                    entity_delta(w, 81, &[(11, 4, 8)]);
                }
            }),
        )
        .await?;
        let view = (source.inspect)(&*ctx.read().await, 0).unwrap();
        assert_eq!(view["movement"], expected);
        match ground {
            1022 => assert_eq!(view["ground"], "Map geometry"),
            1023 => assert_eq!(view["ground"], "No ground contact"),
            _ => assert!(view["ground"].as_str().unwrap().contains("Mover")),
        }
        let paths = &packet.metadata.offsets_info;
        let base = "snapshot/entities/0";
        let span = |k| {
            let range = &paths[&format!("{base}/{k}")];
            (range.offset, range.size)
        };
        assert_eq!(span("ground"), span("ground_entity_id"));
        let changes: Vec<_> = activities(&packet)
            .into_iter()
            .filter(|e| e.kind == "MOVEMENT")
            .collect();
        if matches!(i, 0 | 3 | 8) {
            assert!(changes.is_empty());
        } else {
            assert_eq!(changes.len(), 1);
            assert!(changes[0].text.ends_with(expected));
        }
    }
    Ok(())
}

#[tokio::test]
async fn free_camera_shows_only_public_powerups_and_event_health() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 544 "n\Dark\t\0""#)),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 0, &[(9, 23, 10), (11, 1, 8), (19, 6, 8), (28, 10, 16)]);
        }),
    )
    .await?;
    let events = activities(&packet);
    let shot = events.iter().find(|e| e.kind == "FIRE_WEAPON").unwrap();
    assert_eq!(shot.text, "Dark · LIGHTNING_GUN");
    let view = (world::source().inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(view["effects"], "QUAD | HASTE");
    for key in ["health", "armor", "ammo", "ammo_left"] {
        assert!(view.get(key).is_none());
    }
    let (packet, _, _) = decode(
        &ctx,
        snapshot(3, 1, 0, |w| {
            entity_delta(w, 0, &[(9, 56, 10), (13, 38, 8), (28, 0, 16)]);
        }),
    )
    .await?;
    let events = activities(&packet);
    assert!(
        events
            .iter()
            .any(|e| e.kind == "PAIN" && e.text == "Dark · 38 HP")
    );
    assert!(
        events
            .iter()
            .any(|e| e.kind == "EFFECTS" && e.text.ends_with("Effects ended"))
    );
    let view = (world::source().inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(view["remaining_health"], 38);
    assert!(view.get("health").is_none());
    assert_eq!(view["effects"], "NONE");
    Ok(())
}

// The same two predictable event slots can be inherited by every frame.
// Slot zero and zero armor are deliberately absent from the initial delta.
fn follow_frame(seq: u32, slot: u32, event_seq: u32, ammo: Option<u32>) -> Packet {
    message(seq, |w| {
        w.bits(7, 8);
        w.bits(seq * 50, 32);
        w.bits(if seq == 2 { 0 } else { 1 }, 8);
        w.bits(0, 8);
        w.bits(0, 8);
        w.bits(42, 8);
        for i in 0..42 {
            let (n, width) = match i {
                13 => (event_seq, 16),
                16 | 18 if seq == 2 => (23, 8), // EV_FIRE_WEAPON
                17 if seq == 2 => (15, 8),
                19 if seq == 2 => (4096, 16),
                40 if slot > 0 => (slot, 8),
                41 if seq == 2 => (5, 5), // Rocket Launcher
                _ => {
                    w.bits(0, 1);
                    continue;
                }
            };
            w.bits(1, 1);
            w.bits(n, width);
        }
        w.bits(1, 1);
        w.bits(u32::from(seq == 2), 1);
        if seq == 2 {
            w.bits(1, 16);
            w.bits(84, 16);
        }
        w.bits(0, 1);
        w.bits(u32::from(ammo.is_some()), 1);
        if let Some(ammo) = ammo {
            w.bits(1 << 5, 16);
            w.bits(ammo, 16);
        }
        w.bits(1, 1);
        w.bits(1 << 4, 16);
        w.bits(9000 + seq, 32); // A refreshed expiration is not a new effect.
        w.bits(1023, 10);
    })
}

#[tokio::test]
async fn followed_player_owns_stats_and_only_the_latest_shot_has_snapshot_ammo() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| {
            server_command(w, 1, r#"cs 544 "n\Dark\t\0""#);
            server_command(w, 2, r#"cs 546 "n\Major\t\0""#);
        }),
    )
    .await?;
    let source = world::source();
    let (packet, _, _) = decode(&ctx, follow_frame(2, 0, 4, Some(6))).await?;
    assert!(activities(&packet).is_empty());
    let observer = (source.inspect)(&*ctx.read().await, 1).unwrap();
    assert_eq!(observer["following_id"], 0);
    assert!(observer.get("stats").is_none() && observer.get("weapon").is_none());
    let (packet, _, _) = decode(&ctx, follow_frame(3, 0, 6, Some(4))).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].text, "Dark · ROCKET_LAUNCHER");
    assert_eq!(events[1].text, "Dark · ROCKET_LAUNCHER (4 left)");
    assert_eq!(events[1].objects, [0]);
    assert_eq!(events[1].path, "snapshot/player/event_sequence");
    let view = (source.inspect)(&*ctx.read().await, 0).unwrap();
    assert_eq!(view["health"], 84);
    assert_eq!(view["armor"], 0);
    assert_eq!(view["ammo_left"], 4);
    assert_eq!(view["effects"], "INVISIBILITY");
    assert_eq!(view["movement"], "Running");
    assert_eq!((source.list)(&*ctx.read().await).len(), 2);

    for (seq, ammo, display) in [
        (4, Some(0), "0 left"),
        (5, Some(65535), "unlimited"),
        (6, None, "unlimited"),
    ] {
        let (packet, _, _) = decode(&ctx, follow_frame(seq, 0, seq + 3, ammo)).await?;
        let events = activities(&packet);
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].text,
            format!("Dark · ROCKET_LAUNCHER ({display})")
        );
    }
    let (packet, _, _) = decode(&ctx, follow_frame(7, 2, 200, Some(9))).await?;
    let events = activities(&packet);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "CAMERA");
    assert_eq!(events[0].text, "Following Major");
    assert_eq!(events[0].objects, [2]);
    assert!((source.inspect)(&*ctx.read().await, 0).is_none());
    Ok(())
}
