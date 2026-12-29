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
    let mut packet = Tes3mpPlugin::default()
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
    assert!(data.get("trailing_bits").is_none(), "{data}");
    let events = (Processors.activity_source().unwrap())(&packet).events;
    for event in &events {
        assert!(data.pointer(&format!("/{}", event.path)).is_some());
        assert!(packet.field_bits(&event.path).is_some(), "{}", event.path);
    }
    Ok((packet, data, events))
}

#[tokio::test]
async fn late_name_and_equipment_deltas_preserve_the_guid_and_untouched_slots() -> Result<()> {
    let ctx = context().await?;
    let src = Processors.object_source().unwrap();
    let (_, request, events) = feed(&ctx, message(Op::ID_PLAYER_BASEINFO, 42, |_| {})).await?;
    assert_eq!(request["request"], true);
    assert!(events.is_empty() && (src.list)(&*ctx.read().await).is_empty());
    let (packet, _, events) = feed(&ctx, movement(42, 12.25)).await?;
    assert_eq!(events[0].awaiting_name, Some(42));
    assert_eq!(events[0].path, "position/x");
    // Two zero bytes of the X float cost two flag bits. After a stop
    // bit and five full floats, the remaining two bytes describe X.
    assert_eq!(packet.field_bits("position/x"), Some(227..243));
    assert_eq!(packet.field_bits("direction/rotation_z"), Some(267..271));
    assert!(packet.metadata.msb_first);
    let (packet, data, events) = feed(&ctx, player(42, "Visitor")).await?;
    assert_eq!(data["birthsign"], "The Mage");
    assert_eq!(data["npc_flags"], 8);
    assert_eq!(packet.field_bits("npc_flags").unwrap().len(), 8);
    assert_eq!(events[0].objects, [42]);
    assert_eq!(
        (Processors.activity_source().unwrap())(&packet).identified,
        Some((42, "Visitor".into()))
    );
    feed(&ctx, equipment(42, &[(7, "boots"), (16, "iron_dagger")])).await?;
    feed(&ctx, equipment(42, &[(16, "")])).await?;
    let card = (src.inspect)(&*ctx.read().await, 42).unwrap();
    assert_eq!(card["name"], "Visitor");
    assert_eq!(card["position"]["x"], 12.25);
    assert_eq!(card["equipment"][7]["ref_id"], "boots");
    assert!(card["equipment"][16].is_null());
    let (_, _, events) = feed(&ctx, message(Op::ID_USER_DISCONNECTED, 42, |_| {})).await?;
    assert!(matches!(events[0].transition, ActivityTransition::LeftView));
    assert!(events[0].text.contains("Visitor"));
    assert!((src.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn actor_batches_keep_each_field_range_and_transfer_only_the_moving_actor() -> Result<()> {
    let ctx = context().await?;
    let src = Processors.object_source().unwrap();
    let (_, _, events) = feed(&ctx, actor_list("Inn", 0, &[(12, "rat"), (13, "mudcrab")])).await?;
    let rat = events[0].objects[0];
    let crab = events[1].objects[0];
    assert_ne!(rat, crab);
    let (packet, data, events) = feed(&ctx, actors("INN", &[(12, 1.0), (13, 2.0)], None)).await?;
    assert_eq!(events.len(), 2);
    for (i, id) in [rat, crab].into_iter().enumerate() {
        let path = format!("actors/{i}/position/x");
        assert_eq!(events[i].path, path);
        assert_eq!(events[i].objects, [id]);
        assert_eq!(events[i].group.as_ref().unwrap().subject, id);
        assert_eq!(
            src.selected_id(&data, &format!("actors/{i}/object_id")),
            Some(id)
        );
    }
    assert!(
        packet.field_bits(&events[0].path).unwrap().end
            < packet.field_bits(&events[1].path).unwrap().start
    );
    let (_, _, events) = feed(&ctx, actors("Inn", &[(13, 7.5)], Some("Market"))).await?;
    assert_eq!(events[0].objects, [crab]);
    feed(&ctx, actors("Market", &[(13, 9.0)], None)).await?;
    let other = feed(&ctx, actor_list("Inn", 1, &[(13, "scrib")])).await?.2[0].objects[0];
    assert_ne!(other, crab);
    feed(&ctx, actor_list("Inn", 0, &[(12, "rat")])).await?;
    let state = ctx.read().await;
    assert!((src.inspect)(&state, other).is_none());
    assert!((src.inspect)(&state, rat).is_some());
    let card = (src.inspect)(&state, crab).unwrap();
    assert_eq!(card["position"]["x"], 9.0);
    assert_eq!(card["cell"]["name"], "Market");
    assert!(card["name"].as_str().unwrap().contains("mudcrab"));
    Ok(())
}

#[tokio::test]
async fn same_reference_in_two_cells_is_not_the_same_instance() -> Result<()> {
    let ctx = context().await?;
    let src = Processors.object_source().unwrap();
    feed(&ctx, player(42, "Visitor")).await?;
    let mut ids = vec![];
    for name in ["Inn", "Market"] {
        let (_, _, events) = feed(&ctx, object(name, Op::ID_OBJECT_LOCK, 7, 0)).await?;
        ids.push(events[0].objects[0]);
    }
    assert_ne!(ids[0], ids[1]);
    let (packet, data, events) = feed(&ctx, object("Inn", Op::ID_OBJECT_ACTIVATE, 7, 42)).await?;
    assert_eq!(events[0].objects, [ids[0], 42]);
    assert_eq!(&*events[0].object_types, ["Reference", "Player"]);
    assert!(events[0].text.contains("Visitor"));
    assert_eq!(packet.field_bits(&events[0].path).unwrap().len(), 1);
    assert!(src.mentions(&data, 42) && src.mentions(&data, ids[0]));
    assert!(!src.mentions(&data, ids[1]) && !src.mentions(&data, 99));
    let (_, _, events) = feed(&ctx, object("Inn", Op::ID_OBJECT_DELETE, 7, 0)).await?;
    assert!(matches!(
        events[0].transition,
        ActivityTransition::Destroyed
    ));
    assert!((src.inspect)(&*ctx.read().await, ids[0]).is_none());
    assert!((src.inspect)(&*ctx.read().await, ids[1]).is_some());
    let (_, _, reset) = feed(
        &ctx,
        message(Op::ID_CELL_RESET, 99, |w| {
            w.push(1, 32);
            cell(w, "Market");
        }),
    )
    .await?;
    assert_eq!(reset[0].objects, [ids[1]]);
    assert_eq!((src.list)(&*ctx.read().await).len(), 1);
    Tes3mpPlugin::default().on_disconnect(&DisconnectReason::Requested, &mut *ctx.write().await);
    assert!((src.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn a_truncated_batch_never_applies_a_partial_update() -> Result<()> {
    let ctx = context().await?;
    let mut broken = actors("Inn", &[(1, 12.5), (2, 51.25)], None);
    broken.pop();
    assert!(feed(&ctx, broken).await.is_err());
    assert!(feed(&ctx, equipment(42, &[(19, "outside")])).await.is_err());
    let excessive = message(Op::ID_ACTOR_POSITION, 1, |w| {
        cell(w, "Inn");
        w.push(u32::MAX.into(), 32);
    });
    assert!(feed(&ctx, excessive).await.is_err());
    assert!((Processors.object_source().unwrap().list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[test]
fn one_protocol_decoder_per_supported_incoming_opcode() -> Result<()> {
    let ctx = CtxMap::new();
    let mut group = Processors.get_processors();
    group.pop(); // The final processor projects an already decoded message.
    for &op in Op::ALL {
        let mut count = 0;
        for processor in &mut group {
            count += processor.get_handlers(&op.into(), &ctx)?.len();
        }
        // ID_LOADED is client-only. The other three slots have no
        // corresponding inbound PacketController in TES3MP 0.8.1.
        let expected = usize::from(!matches!(
            op,
            Op::ID_USER_MYID | Op::ID_LOADED | Op::ID_PLAYER_DISPOSITION | Op::ID_PLACEHOLDER
        ));
        assert_eq!(count, expected, "{:?}", Op::get_opcode_name(op));
    }
    Ok(())
}

#[tokio::test]
async fn dynamic_names_reach_existing_cards_and_do_not_leak_into_the_next_stream() -> Result<()> {
    let ctx = context().await?;
    let src = Processors.object_source().unwrap();
    let id = feed(&ctx, object("Inn", Op::ID_OBJECT_LOCK, 17, 0))
        .await?
        .2[0]
        .objects[0];
    let records = message(Op::ID_RECORD_DYNAMIC, 99, |w| {
        w.push(0, 16); // Two activators. Only the derived one has override flags.
        w.push(2, 32);
        for s in [
            "",
            "chest",
            "Guild chest",
            "",
            "",
            "chest",
            "chest_small_01",
            "",
            "small.nif",
            "",
        ] {
            w.string(s);
        }
        w.push(0b010, 3); // Inherit name, replace model, inherit script.
    });
    let (packet, decoded, _) = feed(&ctx, records).await?;
    assert_eq!(decoded["records"][1]["overrides"]["model"], true);
    assert_eq!(
        packet
            .field_bits("records/1/overrides/model")
            .unwrap()
            .len(),
        1
    );
    let card = (src.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(card["name"], "Guild chest · Inn");
    assert_eq!(card["ref_id"], "chest_small_01");
    assert_eq!(card["lock_level"], 25);
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    assert!((src.list)(&*ctx.read().await).is_empty());
    let (_, _, events) = feed(&ctx, object("Inn", Op::ID_OBJECT_LOCK, 17, 0)).await?;
    assert!(!events[0].text.contains("Guild chest"));
    Ok(())
}

#[tokio::test]
async fn technical_packets_are_inspectable_without_activity() -> Result<()> {
    let ctx = context().await?;
    let (_, time, events) = feed(
        &ctx,
        message(Op::ID_WORLD_TIME, 99, |w| {
            w.push(14.5f32.to_bits().into(), 32);
            for v in [16, 6, 427, 1] {
                w.push(v, 32);
            }
            w.push(30f32.to_bits().into(), 32);
        }),
    )
    .await?;
    assert_eq!(time["hour"], 14.5);
    assert!(events.is_empty());
    for id in [
        Op::ID_PLAYER_BEHAVIOR,
        Op::ID_PLAYER_INPUT,
        Op::ID_PLAYER_REST,
    ] {
        let (_, v, events) = feed(&ctx, message(id, 99, |_| {})).await?;
        assert_eq!(v["guid"], 99);
        assert!(events.is_empty());
    }
    assert!((Processors.object_source().unwrap().list)(&*ctx.read().await).is_empty());
    Ok(())
}
