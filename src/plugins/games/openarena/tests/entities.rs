use super::super::activity::collect;
use super::*;

#[tokio::test]
async fn hidden_body_is_distinct_from_an_invisible_player_and_keeps_its_slot() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| {
            server_command(w, 1, r#"cs 547 "n\^1Dark\t\0""#);
            server_command(w, 2, r#"cs 548 "n\Viewer\t\3""#);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 3, &[(11, 10, 8), (17, 1, 19), (20, 3, 8)]);
            entity_delta(w, 4, &[(11, 10, 8), (20, 4, 8)]);
            // The entity from oa_dm1. Both halves of the model are in the final death pose.
            entity_delta(
                w,
                65,
                &[(11, 10, 8), (12, 5, 8), (14, 5, 8), (17, 1, 19), (20, 3, 8)],
            );
            entity_delta(w, 66, &[(11, 10, 8)]);
            entity_delta(w, 75, &[(11, 10, 8), (17, 1, 19)]);
        }),
    )
    .await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &data["snapshot"]["entities"];
    let body = &rows[2];
    assert_eq!(body["entity_id"], 65);
    assert_eq!(body["client_id"], 3);
    assert_eq!(body["name"], "Dark");
    assert_eq!(body["object_type"], "Corpse");
    assert_eq!(body["entity_type"], 10);
    assert_eq!(body["description"], "Hidden body left after respawn.");
    assert_eq!(rows[0]["object_type"], "Player");
    assert_eq!(rows[0]["name"], "Dark");
    assert_eq!(rows[1]["description"], "Spectator without a player model.");
    assert_eq!(rows[3]["object_type"], "Invisible");
    assert_eq!(rows[4]["object_type"], "Invisible");
    assert!(
        packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/2/entity_type")
    );
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/2/description")
    );
    let source = world::source();
    assert!(source.mentions(body, 3));
    let (data, _, _) = handle(
        &ctx,
        snapshot(3, 1, 0, |w| {
            entity_delta(w, 65, &[(5, 100, 0)]);
        }),
    )
    .await?;
    assert_eq!(
        data["snapshot"]["entities"][0]["description"],
        body["description"]
    );
    {
        let ctx = ctx.read().await;
        let row = (source.list)(&ctx)
            .into_iter()
            .find(|r| r.id == 65)
            .unwrap();
        assert_eq!((row.kind, row.name.as_str()), ("Corpse", "Dark"));
        assert_eq!(
            (source.inspect)(&ctx, 65).unwrap()["description"],
            body["description"]
        );
    }
    let (packet, _, _) = decode(
        &ctx,
        snapshot(4, 1, 0, |w| {
            w.bits(65, 10);
            w.bits(1, 1);
        }),
    )
    .await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let removal = &data["snapshot"]["entities"][0];
    assert_eq!(removal["name"], "Dark");
    assert_eq!(removal["description"], body["description"]);
    assert_eq!(collect(&packet).events[0].kind, "LEFT_VIEW");
    assert!((source.inspect)(&*ctx.read().await, 65).is_none());
    Ok(())
}

#[tokio::test]
async fn sound_timing_and_camera_roll_are_not_player_references() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| {
            server_command(w, 1, r#"cs 295 "sound/world/wind.wav""#);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 81, &[(11, 7, 8), (13, 7, 8), (20, 3, 8), (50, 25, 16)]);
            entity_delta(w, 82, &[(11, 6, 8), (20, 32, 8), (28, 1, 16), (34, 128, 0)]);
            entity_delta(w, 83, &[(11, 6, 8), (1, 40, 0), (34, 40, 0)]);
            entity_delta(w, 84, &[(11, 7, 8), (31, 7, 8)]);
        }),
    )
    .await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &json["snapshot"]["entities"];
    let source = world::source();
    assert_eq!(rows[0]["sound_name"], "sound/world/wind.wav");
    assert_eq!(rows[0]["interval_ms"], 2500);
    assert_eq!(rows[0]["interval_variation_ms"], 300);
    assert!(!source.mentions(&rows[0], 3));
    assert_eq!(rows[1]["camera_roll_deg"], 45.0);
    assert_eq!(rows[1]["camera_swing"], true);
    assert_eq!(rows[1]["camera_x"], 128.0);
    assert!(!source.mentions(&rows[1], 32));
    assert_eq!(rows[1]["name"], "Camera portal");
    assert_eq!(rows[2]["name"], "Mirror");
    assert_eq!(rows[3]["description"], "Plays a looping sound.");
    assert_eq!(rows[3]["sound_name"], "sound/world/wind.wav");
    for path in [
        "0/interval_variation_ms",
        "0/interval_ms",
        "1/camera_roll_deg",
        "1/camera_swing",
        "1/camera_x",
    ] {
        assert!(
            packet
                .metadata
                .offsets_info
                .contains_key(&format!("snapshot/entities/{path}"))
        );
    }
    for path in packet.metadata.offsets_info.keys() {
        assert!(json.pointer(&format!("/{path}")).is_some(), "{path}");
    }
    let (packet, _, _) = decode(
        &ctx,
        snapshot(3, 1, 0, |w| {
            entity_delta(w, 81, &[(20, 4, 8)]);
            entity_delta(w, 82, &[(20, 16, 8)]);
        }),
    )
    .await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &json["snapshot"]["entities"];
    assert_eq!(rows[0]["interval_variation_ms"], 400);
    assert_eq!(rows[1]["camera_roll_deg"], 22.5);
    assert!(rows[0].get("interval_ms").is_none());
    assert!(
        !packet
            .metadata
            .offsets_info
            .contains_key("snapshot/entities/0/sound_name")
    );
    let view = (source.inspect)(&*ctx.read().await, 81).unwrap();
    assert_eq!(view["interval_ms"], 2500);
    assert_eq!(view["interval_variation_ms"], 400);
    assert!(view.get("client_id").is_none());
    Ok(())
}

#[tokio::test]
async fn world_objects_use_the_meaning_of_their_own_network_fields() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| {
            server_command(w, 1, r#"cs 0 "\g_gametype\6""#);
            server_command(w, 2, r#"cs 547 "n\Dark\t\1""#);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 72, &[(36, 1, 8)]); // Rocket Launcher inherited from the baseline.
            entity_delta(w, 73, &[(11, 3, 8), (18, 3, 10), (19, 5, 8)]);
            entity_delta(w, 74, &[(11, 5, 8), (34, 400, 0)]);
            entity_delta(w, 75, &[(11, 8, 8), (33, 640, 0)]);
            entity_delta(w, 76, &[(11, 9, 8)]);
            entity_delta(w, 77, &[(11, 11, 8), (18, 3, 10)]);
            entity_delta(w, 78, &[(11, 12, 8), (29, 1, 8), (36, 255, 8)]);
            entity_delta(w, 79, &[(11, 78, 8), (18, 3, 10), (38, u32::MAX, 32)]);
            entity_delta(w, 80, &[(11, 2, 8), (29, 254, 8)]);
            entity_delta(w, 81, &[(11, 1, 8), (28, 16, 16)]);
        }),
    )
    .await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &data["snapshot"]["entities"];
    for i in 0..8 {
        assert!(rows[i]["description"].is_string(), "{i}: {}", rows[i]);
    }
    assert_eq!(rows[0]["item_type"], "WEAPON");
    assert_eq!(rows[0]["dropped"], true);
    assert_eq!(rows[1]["name"], "Rocket");
    assert_eq!(rows[1]["shooter_name"], "Dark");
    assert_eq!(rows[2]["end_x"], 400.0);
    assert_eq!(rows[3]["launch_velocity_z"], 640.0);
    assert_eq!(rows[5]["shooter_id"], 3);
    assert_eq!(rows[6]["name"], "Red obelisk");
    assert_eq!(rows[6]["health_percent"], 100.0);
    assert_eq!(rows[7]["name"], "SCORE_PLUM");
    assert_eq!(rows[7]["score_delta"], -1);
    assert_eq!(rows[7]["actor_name"], "Dark");
    assert_eq!(rows[8]["name"], "Item #254");
    assert!(rows[8].get("description").is_none());
    assert_eq!(rows[9]["powerups"], "0x10: INVISIBILITY");
    let offsets = &packet.metadata.offsets_info;
    assert!(!offsets.contains_key("snapshot/entities/0/item_type"));
    for key in [
        "0/dropped",
        "1/shooter_id",
        "2/end_x",
        "3/launch_velocity_z",
        "5/shooter_id",
        "6/health_percent",
        "7/score_delta",
    ] {
        assert!(
            offsets.contains_key(&format!("snapshot/entities/{key}")),
            "{key}"
        );
    }
    for path in offsets.keys() {
        assert!(data.pointer(&format!("/{path}")).is_some(), "{path}");
    }
    let ctx = ctx.read().await;
    for id in 72..80 {
        let view = (world::source().inspect)(&ctx, id).unwrap();
        assert_eq!(view["description"], rows[(id - 72) as usize]["description"]);
    }
    Ok(())
}

#[tokio::test]
async fn spectator_mode_comes_from_player_state_even_for_a_followed_slot_zero() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 544 "n\Angel\t\0""#)),
    )
    .await?;
    for (seq, follow, mode, description) in [
        (2, false, "FREE", "Free spectator camera."),
        (3, true, "FOLLOW", "Following Angel."),
        (4, false, "FREE", "Free spectator camera."),
    ] {
        let start = message(seq, |w| {
            w.bits(7, 8);
            w.bits(seq * 50, 32);
            w.bits(0, 8);
            w.bits(0, 8);
            w.bits(0, 8);
            w.bits(35, 8); // through pm_type
            for index in 0..35 {
                match index {
                    19 => {
                        w.bits(1, 1);
                        w.bits(if follow { 4096 } else { 0 }, 16);
                    }
                    34 => {
                        w.bits(1, 1);
                        w.bits(if follow { 0 } else { 2 }, 8);
                    }
                    _ => w.bits(0, 1),
                }
            }
            w.bits(0, 1);
            w.bits(1023, 10);
        });
        let (json, _, _) = handle(&ctx, start).await?;
        assert_eq!(json["snapshot"]["player"]["following_player"], follow);
        let me = (world::source().inspect)(&*ctx.read().await, 1).unwrap();
        assert_eq!(me["name"], "Observer");
        assert_eq!(me["description"], description);
        assert_eq!(me["spectator_mode"], mode);
    }
    Ok(())
}

#[tokio::test]
async fn all_stock_items_have_specific_descriptions_in_packets_and_the_observer() -> Result<()> {
    use super::super::items;
    let ctx = in_game();
    let source = world::source();
    let (packet, _, _) = decode(
        &ctx,
        snapshot(1, 0, 0, |w| {
            for model in 1..=60 {
                entity_delta(w, 100 + model, &[(11, 2, 8), (29, model, 8)]);
            }
        }),
    )
    .await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let rows = json["snapshot"]["entities"].as_array().unwrap();
    assert_eq!(rows.len(), 60);
    let guard = ctx.read().await;
    let mut descriptions = std::collections::BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let view = (source.inspect)(&guard, 101 + index as u64).unwrap();
        let text = row["description"].as_str().unwrap();
        assert!(
            descriptions.insert(text),
            "duplicate description for {}",
            row["name"]
        );
        assert!(!text.is_empty() && row["item_type"].is_string());
        assert_eq!(view["description"], text);
        assert_eq!(view["item_type"], row["item_type"]);
        assert!(
            !packet
                .metadata
                .offsets_info
                .contains_key(&format!("snapshot/entities/{index}/description"))
        );
    }
    let description = |model: usize| rows[model - 1]["description"].as_str().unwrap();
    assert_eq!(description(5), "Restores 25 HP up to max health.");
    assert_eq!(description(6), "Restores 50 HP up to max health.");
    assert!(description(7).contains("100 HP"));
    assert!(description(9).contains("11 pellets"));
    assert!(description(13).contains("Base ammo 100"));
    assert!(description(22).contains("Lightning Gun ammo by 60"));
    assert!(description(23).contains("Rocket Launcher ammo by 5"));
    assert!(description(28).contains("30 s"));
    assert!(description(33).contains("60 s"));
    assert!(description(38).contains("10 s"));
    assert!(items::details(0, None, false).is_none());
    assert!(items::details(61, None, false).is_none());
    Ok(())
}

#[test]
fn negative_map_counts_use_the_rules_of_the_pickup() {
    use super::super::items;
    for (model, expected) in [
        (5, "Removes 5 HP."),
        (13, "Base ammo 0."),
        (22, "Reduces Lightning Gun ammo by 5."),
        (28, "Reduces Quad Damage time by 5 s."),
    ] {
        let (_, description) = items::details(model, Some(-5), false).unwrap();
        assert!(description.ends_with(expected), "{description}");
    }
}

#[tokio::test]
async fn temporary_events_match_their_actor_and_preserve_parameter_offsets() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 547 "n\Dark\t\0""#)),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            // ET_EVENTS + EV_SHOTGUN, then a predictable EV_USE_ITEM2.
            entity_delta(w, 80, &[(11, 67, 8), (13, 233, 8), (18, 3, 10)]);
            entity_delta(w, 81, &[(11, 39, 8), (17, 16, 19), (18, 3, 10)]);
            entity_delta(w, 82, &[(11, 3, 8), (17, 16, 19)]);
            entity_delta(w, 83, &[(11, 200, 8)]);
        }),
    )
    .await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let rows = &data["snapshot"]["entities"];
    assert_eq!(rows[0]["name"], "SHOTGUN");
    assert_eq!(rows[0]["shooter_name"], "Dark");
    assert_eq!(rows[0]["spread_seed"], 233);
    assert_eq!(
        packet.field_bits("snapshot/entities/0/spread_seed"),
        packet.field_bits("snapshot/entities/0/event_parameter")
    );
    assert_eq!(field_value(&packet, "snapshot/entities/0/spread_seed"), 233);
    assert_eq!(rows[1]["description"], "Used a medkit.");
    assert_eq!(rows[1]["actor_name"], "Dark");
    assert_eq!(rows[1]["flags"], "0x10: PLAYER_EVENT");
    assert_eq!(rows[2]["flags"], "0x10: BOUNCE");
    assert!(rows[2].get("actor_id").is_none());
    assert_eq!(rows[3]["name"], "Event #187");
    assert!(rows[3].get("description").is_none());
    let source = world::source();
    let view = (source.inspect)(&*ctx.read().await, 81).unwrap();
    assert_eq!(view["description"], rows[1]["description"]);
    assert_eq!(view["flags"], rows[1]["flags"]);

    // Missing delta base. Only the entity that resends eType can be labelled.
    let (frame, _, _) = handle(
        &ctx,
        snapshot(4, 1, 0, |w| {
            entity_delta(w, 80, &[(17, 16, 19), (20, 3, 8), (28, 1, 16)]);
            entity_delta(w, 81, &[(11, 7, 8), (20, 3, 8)]);
        }),
    )
    .await?;
    let rows = &frame["snapshot"]["entities"];
    assert_eq!(rows[0]["client_num"], 3);
    assert_eq!(rows[0]["powerups"], 1);
    assert_eq!(rows[0]["flags"], "0x10: PLAYER_EVENT_OR_BOUNCE");
    assert_eq!(rows[1]["interval_variation_ms"], 300);
    assert!(!source.mentions(rows, 3));
    Ok(())
}

#[tokio::test]
async fn invisible_death_and_respawn_keep_the_player_in_activity() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 544 "n\Angel\t\0""#)),
    )
    .await?;
    handle(
        &ctx,
        snapshot(2, 0, 0, |w| entity_delta(w, 0, &[(11, 1, 8)])),
    )
    .await?;
    for (seq, kind, flags, event) in [(3, 10, 1, "DIED"), (4, 1, 0, "RESPAWNED")] {
        let (packet, _, _) = decode(
            &ctx,
            snapshot(seq, 1, 0, |w| {
                entity_delta(w, 0, &[(11, kind, 8), (17, flags, 19)]);
            }),
        )
        .await?;
        let activity = collect(&packet);
        assert_eq!(activity.events.len(), 1);
        assert_eq!(activity.events[0].kind, event);
        assert_eq!(activity.events[0].text, "Angel");
    }
    Ok(())
}
