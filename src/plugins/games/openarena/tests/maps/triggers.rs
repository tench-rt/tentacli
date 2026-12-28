use super::*;

fn trigger_context() -> Result<Arc<RwLock<CtxMap>>> {
    let mut s = session(false);
    let mut game = GameState {
        client_id: 1,
        map_data: Arc::new(map::read(&bsp()[..], None)?),
        ..Default::default()
    };
    game.update(544, r"n\Runner\t\0")?;
    game.update(545, r"n\Observer\t\3")?;
    s.game = Some(Arc::new(game));
    Ok(Arc::new(RwLock::new(context(s))))
}

#[tokio::test]
async fn teleport_out_links_a_unique_brush_and_actor_without_counting_spawns_or_repeats()
-> Result<()> {
    let ctx = trigger_context()?;
    let source = world::source();
    let frame = |seq| {
        snapshot(seq, 0, 0, |w| {
            entity_delta(w, 82, &[(1, 120, 0), (11, 9, 8), (29, 6, 8)]);
            // The hull touches the trigger even though the center is 10 units away.
            entity_delta(w, 150, &[(1, 110, 0), (11, 13 + 43, 8)]);
            entity_delta(w, 151, &[(1, 120, 0), (11, 13 + 42, 8)]);
        })
    };
    let (packet, _, _) = decode(&ctx, frame(1)).await?;
    let events = activity::collect(&packet).events;
    let out = events.iter().find(|e| e.kind == "TELEPORT_OUT").unwrap();
    assert_eq!(out.objects, [150, 0, 82]);
    assert!(out.object_types.contains(&"TeleportTrigger"));
    assert!(out.text.contains("Runner") && out.text.contains("Teleporter *6 (inferred)"));
    assert!(packet.field_bits(&out.path).is_some());
    assert!(
        packet
            .field_bits("snapshot/entities/1/trigger_id")
            .is_none()
    );
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["snapshot"]["entities"][1]["trigger_id"], 82);
    assert!((source.is_id)("trigger_id", 82));
    assert!(
        !events
            .iter()
            .find(|e| e.kind == "TELEPORT_IN")
            .unwrap()
            .objects
            .contains(&82)
    );
    let (repeat, _, _) = decode(&ctx, frame(2)).await?;
    assert!(
        !activity::collect(&repeat)
            .events
            .iter()
            .any(|e| e.objects.contains(&82))
    );
    let view = (source.inspect)(&*ctx.read().await, 82).unwrap();
    assert_eq!(view["activation_count"], 1);
    assert_eq!(view["last_trigger_ms"], 50);
    assert_eq!(view["last_actor_id"], 0);
    assert_eq!(view["last_actor"], "Runner");
    assert_eq!(view["last_match"], "map bounds");
    assert_eq!(view["activation"], "TOUCH");
    Ok(())
}

#[tokio::test]
async fn overlapping_and_out_of_reach_triggers_do_not_claim_an_event() -> Result<()> {
    let ctx = trigger_context()?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(1, 0, 0, |w| {
            entity_delta(w, 82, &[(1, 120, 0), (11, 9, 8), (29, 6, 8)]);
            entity_delta(w, 83, &[(1, 130, 0), (11, 9, 8), (29, 6, 8)]);
            entity_delta(w, 150, &[(1, 125, 0), (11, 13 + 43, 8)]);
            entity_delta(w, 151, &[(1, 170, 0), (11, 13 + 43, 8)]);
            entity_delta(w, 152, &[(1, 119, 0), (11, 13 + 42, 8)]);
        }),
    )
    .await?;
    for event in activity::collect(&packet).events {
        assert!(!event.objects.contains(&82) && !event.objects.contains(&83));
    }
    for id in [82, 83] {
        let view = (world::source().inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(view["activation_count"], 0);
        assert!(view.get("last_actor").is_none());
    }
    Ok(())
}

#[tokio::test]
async fn jump_pad_id_outranks_overlapping_bounds_and_is_used_only_on_a_new_jump() -> Result<()> {
    let ctx = trigger_context()?;
    handle(
        &ctx,
        snapshot(1, 0, 0, |w| {
            for id in [84, 85] {
                entity_delta(w, id, &[(11, 8, 8), (29, 7, 8)]);
            }
        }),
    )
    .await?;
    let jump = |seq| {
        message(seq, |w| {
            w.bits(7, 8);
            w.bits(seq * 50, 32);
            w.bits(1, 8);
            w.bits(0, 8);
            w.bits(0, 8);
            w.bits(47, 8);
            for field in 0..47 {
                let (value, bits) = match field {
                    13 => (1, 16),  // eventSequence
                    16 => (13, 8),  // EV_JUMP_PAD
                    46 => (85, 10), // jumppad_ent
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
    let (packet, _, _) = decode(&ctx, jump(2)).await?;
    let events = activity::collect(&packet).events;
    let event = events.iter().find(|e| e.kind == "JUMP_PAD").unwrap();
    assert_eq!(event.objects, [1, 85]);
    assert_eq!(event.text, "Observer · Jump pad *7");
    assert!(event.object_types.contains(&"PushTrigger"));
    assert_eq!(event.path, "snapshot/player/event_0");
    assert!(packet.field_bits(&event.path).is_some());
    let (repeat, _, _) = decode(&ctx, jump(3)).await?;
    assert!(
        !activity::collect(&repeat)
            .events
            .iter()
            .any(|e| e.kind == "JUMP_PAD")
    );
    let source = world::source();
    let guard = ctx.read().await;
    assert_eq!((source.inspect)(&guard, 84).unwrap()["activation_count"], 0);
    let view = (source.inspect)(&guard, 85).unwrap();
    assert_eq!(view["last_actor"], "Observer");
    assert_eq!(view["last_match"], "jump_pad_entity_id");
    assert_eq!(view["activation_count"], 1);
    Ok(())
}

#[tokio::test]
async fn button_activation_does_not_count_the_return_leg_or_guess_who_pressed_it() -> Result<()> {
    let ctx = trigger_context()?;
    let source = world::source();
    for (seq, x, trajectory, state, count) in [
        (1, 0, 0, "Ready", 0),
        (2, 0, 3, "Activating", 1),
        (3, 4, 0, "Active", 1),
        (4, 4, 3, "Returning", 1),
        (5, 0, 0, "Ready", 1),
        (6, 0, 3, "Activating", 2),
    ] {
        let (packet, _, _) = decode(
            &ctx,
            snapshot(seq, 0, 0, |w| {
                entity_delta(
                    w,
                    81,
                    &[(1, x, 0), (11, 4, 8), (16, trajectory, 8), (29, 3, 8)],
                );
            }),
        )
        .await?;
        let events = activity::collect(&packet).events;
        let activated = events.iter().find(|e| e.kind == "ACTIVATED");
        assert_eq!(activated.is_some(), state == "Activating");
        if let Some(event) = activated {
            assert_eq!(event.objects, [81]);
            assert_eq!(event.path, "snapshot/entities/0/trajectory");
        }
        let view = (source.inspect)(&*ctx.read().await, 81).unwrap();
        assert_eq!(view["mover_state"], state);
        assert_eq!(view["activation_count"], count);
        assert!(view.get("last_actor").is_none());
    }
    Ok(())
}

#[tokio::test]
async fn short_button_press_between_frames_uses_the_offset_and_resets_on_restart() -> Result<()> {
    let ctx = trigger_context()?;
    let draw = |seq| {
        snapshot(seq, 0, 0, |w| {
            entity_delta(w, 81, &[(11, 4, 8), (29, 3, 8)]);
        })
    };
    handle(&ctx, draw(1)).await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 1, 0, |w| {
            entity_delta(w, 81, &[(1, 4, 0)]);
        }),
    )
    .await?;
    let events = activity::collect(&packet).events;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "ACTIVATED");
    assert_eq!(events[0].path, "snapshot/entities/0/x");
    assert!(packet.field_bits(&events[0].path).is_some());
    let source = world::source();
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 81).unwrap()["activation_count"],
        1
    );
    handle(&ctx, message(3, |w| server_command(w, 1, "map_restart"))).await?;
    handle(&ctx, draw(4)).await?;
    let view = (source.inspect)(&*ctx.read().await, 81).unwrap();
    assert_eq!(view["activation_count"], 0);
    assert!(view.get("last_trigger_ms").is_none());
    Ok(())
}

#[tokio::test]
async fn remote_jump_matches_the_previous_contact_once_even_if_the_pad_leaves_view() -> Result<()> {
    let ctx = trigger_context()?;
    let pad = |w: &mut Writer| entity_delta(w, 84, &[(1, 200, 0), (11, 8, 8), (29, 7, 8)]);
    handle(
        &ctx,
        snapshot(1, 0, 0, |w| {
            entity_delta(w, 0, &[(1, 200, 0), (11, 1, 8)]);
            pad(w);
        }),
    )
    .await?;
    let (packet, _, _) = decode(
        &ctx,
        snapshot(2, 0, 0, |w| {
            entity_delta(w, 0, &[(1, 250, 0), (9, 13, 10), (11, 1, 8)]);
            entity_delta(w, 150, &[(11, 13 + 13, 8)]);
        }),
    )
    .await?;
    let events = activity::collect(&packet).events;
    let linked: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "JUMP_PAD" && e.objects.contains(&84))
        .collect();
    assert_eq!(linked.len(), 1);
    assert!(linked[0].text.contains("Runner · Jump pad *7 (inferred)"));
    handle(&ctx, snapshot(3, 0, 0, pad)).await?;
    let view = (world::source().inspect)(&*ctx.read().await, 84).unwrap();
    assert_eq!(view["activation_count"], 1);
    assert_eq!(view["last_actor_id"], 0);
    assert_eq!(view["last_trigger_ms"], 100);
    Ok(())
}
