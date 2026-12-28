use serde_json::{Value, json};
use std::fs;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::{CtxMap, HandlerOutput, Packet, PacketHandler, PacketType, Request};
use crate::plugins::games::uo::{config::Config, game::world, network, protocol};

use super::Inspector;

const MOVING: [u8; 17] = [
    0x77, 0, 0, 0x49, 0x41, 0, 217, 6, 62, 6, 59, 20, 0, 9, 1, 0, 3,
];
const REMOVE: [u8; 5] = [0x1D, 0, 0, 0x49, 0x41];

fn config() -> Config {
    toml::from_str(include_str!("../connection.toml")).unwrap()
}

fn incoming(inspector: &mut Inspector, config: &Config, data: &[u8]) -> (Packet, Value) {
    let mut packet = network::read_packet(data, PacketType::Incoming, config).unwrap();
    assert_eq!(packet.metadata.packet_size, data.len());
    protocol::inspect_incoming(&mut packet, config).unwrap();
    let before = packet.clone();
    if let Some(changes) = inspector.annotate(&mut packet, config).unwrap() {
        inspector.apply(changes);
    }
    assert_eq!(packet.content.body, before.content.body);
    assert_eq!(packet.metadata.packet_name, before.metadata.packet_name);
    let json: Value = serde_json::from_str(&packet.content.json).unwrap();
    for (field, span) in &packet.metadata.offsets_info {
        assert!(span.offset + span.size <= packet.content.body.len());
        assert!(json.pointer(&format!("/{field}")).is_some(), "{field}");
    }
    for (field, old) in before.metadata.offsets_info {
        let span = &packet.metadata.offsets_info[&field];
        assert_eq!((span.offset, span.size), (old.offset, old.size));
    }
    (packet, json)
}

fn mobile_name(name: &str) -> Vec<u8> {
    let mut data = vec![0x98, 0, 37, 0, 0, 0x49, 0x41];
    data.extend_from_slice(name.as_bytes());
    data.resize(37, 0);
    data
}

#[test]
fn activity_world_entry_and_mobile_visibility_follow_changes_only() {
    use crate::client::{ActivityTransition, ProcessorPlugin};
    use crate::plugins::games::uo::game::Processors;

    let cfg = config();
    let mut session = Inspector::default();
    let source = Processors.activity_source().unwrap();
    let mut confirm = vec![0x1B, 0, 0, 0, 42];
    confirm.resize(37, 0);
    let (login, _) = incoming(&mut session, &cfg, &confirm);
    let event = &source(&login).events[0];
    assert_eq!(event.kind, "ENTER_WORLD");
    assert_eq!(event.objects, [42]);
    assert_eq!(login.field_bits(&event.path), Some(0..32));

    let map = [0xBF, 0, 6, 0, 8, 0];
    let (facet, _) = incoming(&mut session, &cfg, &map);
    let event = &source(&facet).events[0];
    assert_eq!(event.kind, "MAP");
    assert_eq!(event.text, "Felucca");
    assert_eq!(facet.field_bits(&event.path), Some(16..24));
    assert!(
        source(&incoming(&mut session, &cfg, &map).0)
            .events
            .is_empty()
    );

    let mut frame = MOVING[1..].to_vec();
    frame.extend([0; 4]);
    let mut player = frame.clone();
    player[..4].copy_from_slice(&42u32.to_be_bytes());
    let own = protocol::frame(0x78, true, &player).unwrap();
    assert!(
        source(&incoming(&mut session, &cfg, &own).0)
            .events
            .is_empty()
    );
    let mobile = protocol::frame(0x78, true, &frame).unwrap();
    let (first, _) = incoming(&mut session, &cfg, &mobile);
    let event = &source(&first).events[0];
    assert!(event.transition == ActivityTransition::Appeared);
    assert_eq!(event.objects, [18753]);
    assert_eq!(event.path, "mobile/serial");
    assert_eq!(first.field_bits(&event.path), Some(0..32));
    assert!(first.field_bits("mobile/entered_view").is_none());
    for frame in [&mobile[..], &MOVING] {
        assert!(
            source(&incoming(&mut session, &cfg, frame).0)
                .events
                .is_empty()
        );
    }

    let (idle, _) = incoming(&mut session, &cfg, &[0xE2, 0, 0, 0x49, 0x41, 0, 5, 0, 0, 1]);
    let event = &source(&idle).events[0];
    assert_eq!(event.kind, "ANIMATION");
    assert_eq!(event.text, "Dog · Fidget2");
    assert_eq!(idle.field_bits(&event.path), Some(64..72));
    let (emote, _) = incoming(&mut session, &cfg, &[0xE2, 0, 0, 0x49, 0x41, 0, 7, 0, 0, 0]);
    let event = &source(&emote).events[0];
    assert_eq!(event.text, "Dog · Bow");
    assert_eq!(emote.field_bits(&event.path), Some(48..64));
    let (left, _) = incoming(&mut session, &cfg, &REMOVE);
    assert!(source(&left).events[0].transition == ActivityTransition::LeftView);
    assert!(
        source(&incoming(&mut session, &cfg, &REMOVE).0)
            .events
            .is_empty()
    );
    assert_eq!(
        source(&incoming(&mut session, &cfg, &MOVING).0).events[0].kind,
        "APPEARED"
    );
    assert_eq!(source(&first).events[0].kind, "APPEARED");
}

#[test]
fn activity_motion_compares_positions_and_facing_per_visible_mobile() {
    use crate::client::ProcessorPlugin;
    let cfg = config();
    let mut session = Inspector::default();
    let source = crate::plugins::games::uo::game::Processors
        .activity_source()
        .unwrap();
    let mut read = |frame: &[u8]| {
        let packet = incoming(&mut session, &cfg, frame).0;
        let events = source(&packet).events;
        for event in &events {
            assert!(packet.field_bits(&event.path).is_some());
        }
        events
    };
    let mut dog = MOVING;
    assert_eq!(read(&dog)[0].kind, "APPEARED");
    dog[12] = 2;
    let turn = &read(&dog)[0];
    assert_eq!((turn.kind, turn.path.as_str()), ("TURN", "direction"));
    assert_eq!(turn.group.as_ref().unwrap().action, "MOVEMENT");
    assert!(!turn.object_only && turn.text.contains("NORTH → EAST"));
    dog[8] += 1;
    let step = &read(&dog)[0];
    assert_eq!((step.kind, step.path.as_str()), ("MOVE", "x"));
    assert_eq!(step.group.as_ref().unwrap().subject, step.objects[0]);
    assert!(!step.object_only && step.text.contains("Dog · (1599, 1595, 20) EAST"));
    assert_eq!(step.objects, [18753]);
    assert!(read(&dog).is_empty());
    dog[15] = 0x40; // War mode alone does not move the mobile.
    assert!(read(&dog).is_empty());
    dog[10] += 1;
    dog[12] = 0x84;
    let run = read(&dog);
    assert_eq!(run.len(), 1);
    assert_eq!((run[0].kind, run[0].path.as_str()), ("RUN", "y"));
    // A new equipment snapshot can include a corrected position as well.
    let mut snapshot = dog[1..].to_vec();
    snapshot[10] += 1;
    snapshot.extend([0; 4]);
    let full = protocol::frame(0x78, true, &snapshot).unwrap();
    let changed = read(&full);
    assert_eq!(changed[0].path, "mobile/z");
    assert!(read(&full).is_empty());
    assert_eq!(read(&REMOVE)[0].kind, "LEFT_VIEW");
    assert_eq!(read(&MOVING)[0].kind, "APPEARED");
}

#[test]
fn activity_marks_known_food_and_potion_requests_without_assuming_consumption() {
    use crate::client::ProcessorPlugin;
    let cfg = config();
    let source = crate::plugins::games::uo::game::Processors
        .activity_source()
        .unwrap();
    for (graphic, kind) in [
        (0x0F0Cu16, "POTION_REQUEST"),
        (0x09D0, "FOOD_REQUEST"),
        (0x0F0E, "USE_REQUEST"),
    ] {
        let mut session = Inspector::default();
        let mut frame = [0x1A, 0, 14, 0x40, 0, 0, 1, 0, 0, 0, 8, 0, 9, 0];
        frame[7..9].copy_from_slice(&graphic.to_be_bytes());
        incoming(&mut session, &cfg, &frame);
        let mut click = protocol::decode(&[6, 0x40, 0, 0, 1], PacketType::Outgoing, &cfg).unwrap();
        session.annotate(&mut click, &cfg).unwrap();
        let event = &source(&click).events[0];
        assert_eq!(event.kind, kind);
        assert_eq!(event.objects, [0x4000_0001]);
        assert_eq!(click.field_bits(&event.path), Some(0..32));
        assert!(click.field_bits("item_graphic").is_none());
    }
}

#[test]
fn activity_remembers_the_mobile_at_click_time_without_marking_it_as_an_npc() {
    use crate::client::{Processor, ProcessorPlugin};
    use crate::plugins::games::uo::game::Processors;
    let cfg = Arc::new(config());
    let mut inspector = Inspector::default();
    incoming(&mut inspector, &cfg, &MOVING);
    incoming(&mut inspector, &cfg, &mobile_name("Alder"));
    let (hit, _) = incoming(&mut inspector, &cfg, &[0x0B, 0, 0, 0x49, 0x41, 0, 9]);
    let mut click = protocol::decode(&[6, 0, 0, 0x49, 0x41], PacketType::Outgoing, &cfg).unwrap();
    let mut ctx = CtxMap::default();
    ctx.insert(cfg.clone());
    ctx.insert(inspector);
    world::WorldProcessor
        .inspect_outgoing(&mut click, &ctx)
        .unwrap();
    incoming(ctx.get_mut::<Inspector>().unwrap(), &cfg, &REMOVE);
    let source = Processors.activity_source().unwrap();
    let event = &source(&click).events[0];
    assert_eq!(event.kind, "INTERACT");
    assert_eq!(event.text, "Alder");
    assert_eq!(event.objects, [18753]);
    assert_eq!(event.object_types.as_ref(), ["Animal"]);
    assert_eq!(click.field_bits(&event.path), Some(0..32));
    assert!(click.field_bits("serial_name").is_none());
    assert!(source(&hit).events[0].text.contains("Alder"));
}

#[test]
fn activity_resolves_order_items_but_leaves_dialog_serials_alone() {
    use crate::client::{Processor, ProcessorPlugin};
    use crate::plugins::games::uo::game::Processors;

    let cfg = Arc::new(config());
    let mut inspector = Inspector::default();
    incoming(&mut inspector, &cfg, &mobile_name("Alder"));
    let coin = [0x1A, 0, 14, 0x40, 0, 0, 1, 0x0E, 0xED, 0, 8, 0, 9, 0];
    incoming(&mut inspector, &cfg, &coin);
    let mut ctx = CtxMap::default();
    ctx.insert(cfg.clone());
    ctx.insert(inspector);
    let inspect = |frame: &[u8]| {
        let mut packet = network::read_packet(frame, PacketType::Outgoing, &cfg).unwrap();
        world::WorldProcessor
            .inspect_outgoing(&mut packet, &ctx)
            .unwrap();
        packet
    };
    let source = Processors.activity_source().unwrap();
    let order = inspect(&[0x9F, 0, 15, 0, 0, 0x49, 0x41, 0, 1, 0x40, 0, 0, 1, 0, 2]);
    let event = &source(&order).events[0];
    assert_eq!(event.text, "gold coin × 2 · Alder");
    assert_eq!(order.field_bits(&event.path), Some(48..80));
    let reply = inspect(&[0x7D, 0, 0, 0x49, 0x41, 0, 19, 0, 7, 0, 19, 0, 19]);
    assert!(!reply.content.json.contains("Alder"));
    assert!(source(&reply).events[0].objects.is_empty());
}

fn properties(id: u32, cliloc: u32, args: &str) -> Vec<u8> {
    let mut body = vec![0, 1];
    body.extend(id.to_be_bytes());
    body.extend([0, 0, 0, 0, 0, 3]);
    body.extend(cliloc.to_be_bytes());
    let bytes: Vec<u8> = args.encode_utf16().flat_map(u16::to_le_bytes).collect();
    body.extend((bytes.len() as u16).to_be_bytes());
    body.extend(bytes);
    body.extend([0; 4]);
    protocol::frame(0xD6, true, &body).unwrap()
}

fn world_context(cfg: &Arc<Config>) -> Arc<RwLock<CtxMap>> {
    let mut ctx = CtxMap::default();
    ctx.insert(cfg.clone());
    ctx.insert(Inspector::default());
    Arc::new(RwLock::new(ctx))
}

async fn handle(context: &Arc<RwLock<CtxMap>>, data: &[u8]) -> (Value, Vec<HandlerOutput>) {
    let cfg = Config::shared(&*context.read().await).unwrap().clone();
    let mut packet = network::read_packet(data, PacketType::Incoming, &cfg).unwrap();
    let output = world::Handler
        .handle(&mut packet, context.clone())
        .await
        .unwrap();
    (serde_json::from_str(&packet.content.json).unwrap(), output)
}

fn apply(ctx: &mut CtxMap, mut outputs: Vec<HandlerOutput>) {
    let [HandlerOutput::Requests(requests)] = outputs.as_mut_slice() else {
        panic!("Expected a context update");
    };
    let [Request::SetContext(callback)] = requests.as_mut_slice() else {
        panic!("Expected SetContext");
    };
    callback.take().unwrap()(ctx);
}

#[tokio::test]
async fn login_packets_can_be_annotated_before_world_setup() {
    let mut ctx = CtxMap::default();
    ctx.insert(Arc::new(config()));
    let context = Arc::new(RwLock::new(ctx));

    let (mobile, output) = handle(&context, &MOVING).await;

    assert_eq!(mobile["body_name"], "Dog");
    assert!(output.is_empty());
    assert!(context.read().await.get::<Inspector>().is_none());
}

#[tokio::test]
async fn object_source_merges_status_and_individual_vitals() {
    let cfg = Arc::new(config());
    let context = world_context(&cfg);
    let source = Inspector::source();
    let mut body = vec![0, 0, 0x49, 0x41];
    body.extend_from_slice(b"Scout");
    body.resize(34, 0);
    body.extend([0, 53, 0, 70, 0, 1, 0]);
    for stat in [46_u16, 35, 10, 30, 35, 8, 10] {
        body.extend(stat.to_be_bytes());
    }
    body.extend([0; 8]);
    let status = protocol::frame(0x11, true, &body).unwrap();
    let mana = [0xA2, 0, 0, 0x49, 0x41, 0, 10, 0, 7];
    for frame in [MOVING.as_slice(), &status, &mana] {
        let (_, events) = handle(&context, frame).await;
        apply(&mut *context.write().await, events);
    }
    let state = (source.inspect)(&*context.read().await, 18753).unwrap();
    assert_eq!(state["mana"], 7);
    assert_eq!(state["max_mana"], 10);
    assert_eq!(state["stamina"], 30);
    assert_eq!(state["strength"], 46);
    assert!(state.get("stats").is_none());
}

#[tokio::test]
async fn object_source_tracks_visible_state_and_excludes_late_replies() {
    let cfg = Arc::new(config());
    let context = world_context(&cfg);
    let source = Inspector::source();
    let id = 18753;
    let hits = [0xA1, 0, 0, 0x49, 0x41, 0, 70, 0, 53];
    for frame in [MOVING.as_slice(), &mobile_name("Scout"), &hits] {
        let (_, events) = handle(&context, frame).await;
        apply(&mut *context.write().await, events);
    }
    {
        let ctx = context.read().await;
        let rows = (source.list)(&ctx);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].kind, "Animal");
        assert_eq!(rows[0].name, "Scout");
        let state = (source.inspect)(&ctx, id).unwrap();
        assert_eq!(state["hits"], 53);
        assert_eq!(state["x"], 1598);
        assert!((source.inspect)(&ctx, id + (1 << 32)).is_none());
    }
    for frame in [REMOVE.as_slice(), &mobile_name("Late")] {
        let (_, events) = handle(&context, frame).await;
        let mut ctx = context.write().await;
        apply(&mut ctx, events);
        assert!((source.list)(&ctx).is_empty());
        assert!((source.inspect)(&ctx, id).is_none());
    }
    let (_, events) = handle(&context, &MOVING).await;
    let mut ctx = context.write().await;
    apply(&mut ctx, events);
    let state = (source.inspect)(&ctx, id).unwrap();
    assert!(state.get("hits").is_none());
    assert!(state.get("name").is_none());
}

#[tokio::test]
async fn world_objects_and_lookups_change_only_on_set_context() {
    let cfg = Arc::new(config());
    let context = world_context(&cfg);
    let swing = [0x2F, 0, 0, 0, 0x49, 0x41, 0, 0, 0, 42];

    let (mobile, create) = handle(&context, &MOVING).await;
    assert_eq!(mobile["body_name"], "Dog");
    let (before, output) = handle(&context, &swing).await;
    assert!(before.get("attacker_name").is_none());
    assert!(output.is_empty());
    {
        let mut ctx = context.write().await;
        let inspector = ctx.get_mut::<Inspector>().unwrap();
        assert!(inspector.next_query(&cfg).unwrap().is_none());
        apply(&mut ctx, create);
    }

    let (_, rename) = handle(&context, &mobile_name("Scout")).await;
    assert_eq!(handle(&context, &swing).await.0["attacker_name"], "Dog");
    apply(&mut *context.write().await, rename);
    let (removed, remove) = handle(&context, &REMOVE).await;
    assert_eq!(removed["name"], "Scout");
    assert_eq!(handle(&context, &swing).await.0["attacker_name"], "Scout");
    apply(&mut *context.write().await, remove);
    assert!(
        handle(&context, &swing)
            .await
            .0
            .get("attacker_name")
            .is_none()
    );
}

#[tokio::test]
async fn set_context_does_not_restore_already_sent_queries() {
    let cfg = Arc::new(config());
    let context = world_context(&cfg);
    let (_, first) = handle(&context, &MOVING).await;
    apply(&mut *context.write().await, first);

    let mut other = MOVING;
    other[4] += 1;
    let (_, second) = handle(&context, &other).await;
    let mut ctx = context.write().await;
    let next = |ctx: &mut CtxMap| {
        ctx.get_mut::<Inspector>()
            .unwrap()
            .next_query(&cfg)
            .unwrap()
    };
    assert_eq!(next(&mut ctx).unwrap().content.body, MOVING[1..5]);
    apply(&mut ctx, second);
    assert_eq!(next(&mut ctx).unwrap().content.body, other[1..5]);
    assert!(next(&mut ctx).is_none());
}

#[test]
fn removal_keeps_identity_for_duplicates_until_the_serial_reappears() {
    let cfg = config();
    let mut session = Inspector::default();
    let (pkt, dog) = incoming(&mut session, &cfg, &MOVING);
    assert_eq!(dog["serial"], 18753);
    assert_eq!(dog["serial_hex"], "0x00004941");
    assert_eq!(dog["body_name"], "Dog");
    assert_eq!(dog["object_type"], "Animal");
    assert!(dog.get("name").is_none());
    assert_eq!(dog["notoriety_name"], "CanBeAttacked");
    assert_eq!(dog["direction"], "NORTH");
    assert_eq!(dog["running"], false);
    assert_eq!(dog["flags"], "0x00: NONE");
    assert_eq!(pkt.metadata.offsets_info["body_name"].offset, 4);
    assert_eq!(pkt.metadata.offsets_info["direction"].offset, 11);
    let (reply, _) = incoming(&mut session, &cfg, &mobile_name("Alder"));
    assert_eq!(reply.metadata.offsets_info["name"].size, 30);
    let (movement, named) = incoming(&mut session, &cfg, &MOVING);
    assert_eq!(named["name"], "Alder");
    assert!(!movement.metadata.offsets_info.contains_key("name"));
    let (removed, json) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(
        json,
        json!({
            "serial": 18753, "serial_hex": "0x00004941",
            "name": "Alder", "object_type": "Animal", "body_name": "Dog",
            "description": "Remove a character or creature from view.", "left_view": true,
            "last_position": { "x": 1598, "y": 1595, "z": 20 }
        })
    );
    let spans = removed.metadata.offsets_info;
    assert_eq!(spans.len(), 2);
    for key in ["serial", "serial_hex"] {
        assert_eq!((spans[key].offset, spans[key].size), (0, 4));
    }
    let (_, hp) = incoming(
        &mut session,
        &cfg,
        &[0xA1, 0, 0, 0x49, 0x41, 0, 200, 0, 150],
    );
    assert!(hp.get("name").is_none());
    let mut duplicate = json;
    duplicate.as_object_mut().unwrap().remove("left_view");
    assert_eq!(incoming(&mut session, &cfg, &REMOVE).1, duplicate);
    assert!(session.next_query(&cfg).unwrap().is_none());
    assert!(
        incoming(&mut session, &cfg, &MOVING)
            .1
            .get("name")
            .is_none()
    );
    assert_eq!(
        session
            .next_query(&cfg)
            .unwrap()
            .unwrap()
            .metadata
            .packet_name,
        "NAME_REQUEST"
    );
}

#[test]
fn removal_distinguishes_a_missing_name_from_an_unknown_model() {
    let cfg = config();
    let mut session = Inspector::default();
    for (frame, kind) in [(REMOVE, "Mobile"), ([0x1D, 0x40, 0, 0, 3], "Item")] {
        let (packet, json) = incoming(&mut session, &cfg, &frame);
        assert_eq!(json["object_type"], kind);
        assert!(json["description"].as_str().unwrap().contains("unknown"));
        assert_eq!(packet.metadata.offsets_info.len(), 2);
        assert!(json.get("last_position").is_none());
        assert!(json.get("name").is_none());
        assert!(json.get("body_name").is_none());
    }
    incoming(&mut session, &cfg, &MOVING);
    let (_, dog) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(dog["object_type"], "Animal");
    assert_eq!(dog["body_name"], "Dog");
    assert!(dog.get("name").is_none());
    incoming(&mut session, &cfg, &mobile_name("Alder"));
    let (_, duplicate) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(duplicate["name"], "Alder");
    assert_eq!(duplicate["body_name"], "Dog");
    assert!(session.next_query(&cfg).unwrap().is_none());
    let mut unknown = MOVING;
    unknown[5..7].fill(0xff);
    incoming(&mut session, &cfg, &unknown);
    let (_, next) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(next["body"], 65535);
    assert!(next.get("name").is_none());
    assert!(next.get("body_name").is_none());
}

#[test]
fn speech_identifies_a_mobile_without_a_movement_or_a_query() {
    let cfg = config();
    let mut session = Inspector::default();
    let mut body = vec![0, 0, 0x49, 0x41, 0, 217, 0, 0, 0, 0, 3];
    body.extend(b"Alder");
    body.resize(41, 0);
    body.extend(b"Woof!\0");
    incoming(
        &mut session,
        &cfg,
        &protocol::frame(0x1C, true, &body).unwrap(),
    );
    let (_, dog) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(dog["name"], "Alder");
    assert_eq!(dog["body_name"], "Dog");
    assert_eq!(dog["object_type"], "Animal");
    assert!(dog.get("last_position").is_none());
    assert!(session.next_query(&cfg).unwrap().is_none());
}

#[test]
fn removal_uses_the_latest_world_position_even_when_the_map_arrives_late() {
    let cfg = config();
    let mut session = Inspector::default();
    incoming(&mut session, &cfg, &MOVING);
    incoming(&mut session, &cfg, &[0xBF, 0, 6, 0, 8, 0]);
    let boat = [
        0xF6, 0, 28, 0x40, 0, 0, 7, 1, 0, 0, 0, 10, 0, 11, 0, 0, 0, 1, 0, 0, 0x49, 0x41, 0, 11, 0,
        12, 0xff, 0xfb,
    ];
    incoming(&mut session, &cfg, &boat);
    let (packet, removed) = incoming(&mut session, &cfg, &REMOVE);
    assert_eq!(removed["body_name"], "Dog");
    assert_eq!(
        removed["last_position"],
        json!({
            "x": 11, "y": 12, "z": -5, "map_name": "Felucca"
        })
    );
    assert_eq!(packet.metadata.offsets_info.len(), 2);
    assert!(session.next_query(&cfg).unwrap().is_none());
}

#[test]
fn removal_does_not_show_stale_ground_coordinates_for_inventory_items() {
    let cfg = config();
    let mut session = Inspector::default();
    let drop = [0x1A, 0, 14, 0x40, 0, 0, 1, 0x0e, 0xed, 0, 8, 0, 9, 0];
    incoming(&mut session, &cfg, &drop);
    let mut bag = vec![0x25, 0x40, 0, 0, 1, 0x0E, 0xED, 0, 0, 1, 0, 3, 0, 9];
    bag.resize(21, 0);
    incoming(&mut session, &cfg, &bag);
    let (_, removed) = incoming(&mut session, &cfg, &[0x1D, 0x40, 0, 0, 1]);
    assert_eq!(removed["graphic_name"], "gold coin");
    assert!(removed.get("last_position").is_none());
}

#[test]
fn removal_uses_the_adjusted_item_graphic_and_distinguishes_multis() {
    let cfg = config();
    let mut session = Inspector::default();
    let remove = [0x1D, 0x40, 0, 0, 1];
    let drop = [0x1A, 0, 15, 0x40, 0, 0, 1, 0x8e, 0xec, 1, 0, 8, 0, 9, 0];
    let (_, item) = incoming(&mut session, &cfg, &drop);
    assert_eq!(item["graphic_name"], "gold coin");
    let (_, removed) = incoming(&mut session, &cfg, &remove);
    assert_eq!(removed["object_type"], "Item");
    assert_eq!(removed["graphic_name"], "gold coin");
    let mut multi = vec![0xF3, 0, 1, 2, 0x40, 0, 0, 1, 0x0E, 0xED];
    multi.resize(26, 0);
    incoming(&mut session, &cfg, &multi);
    let (_, removed) = incoming(&mut session, &cfg, &remove);
    assert_eq!(removed["object_type"], "Multi");
    assert_eq!(removed["graphic"], 0x0EED);
    assert!(removed.get("graphic_name").is_none());
}

#[test]
fn nested_mobile_equipment_combat_and_map_change() {
    let cfg = config();
    let mut session = Inspector::default();
    incoming(&mut session, &cfg, &[0xBF, 0, 6, 0, 8, 0]);
    let mut body = MOVING[1..].to_vec();
    body.extend([0x40, 0, 0, 3, 0x0E, 0x75, 21, 0, 0, 0, 0, 0, 0]);
    let frame = protocol::frame(0x78, true, &body).unwrap();
    let (pkt, json) = incoming(&mut session, &cfg, &frame);
    assert_eq!(json["mobile"]["body_name"], "Dog");
    assert_eq!(json["mobile"]["name_status"], "Name not received yet");
    assert!(!pkt.metadata.offsets_info.contains_key("mobile/name_status"));
    assert_eq!(json["equipment"][0]["layer_name"], "Backpack");
    assert_eq!(json["equipment"][0]["graphic_name"], "backpack");
    assert_eq!(
        pkt.metadata.offsets_info["equipment/0/graphic_name"].offset,
        20
    );
    let (_, opl) = incoming(
        &mut session,
        &cfg,
        &properties(18753, 1050045, "Lord \tAlder\t the brave"),
    );
    assert_eq!(opl["properties"][0]["text"], "Lord Alder the brave");
    let (pkt, known) = incoming(&mut session, &cfg, &frame);
    assert_eq!(known["mobile"]["name"], "Alder");
    assert!(known["mobile"].get("name_status").is_none());
    assert!(!pkt.metadata.offsets_info.contains_key("mobile/name"));
    let (packet, swing) = incoming(
        &mut session,
        &cfg,
        &[0x2F, 0, 0, 0, 0x49, 0x41, 0, 0, 0, 42],
    );
    assert_eq!(swing["attacker_name"], "Alder");
    assert!(!packet.metadata.offsets_info.contains_key("attacker_name"));
    assert!(swing.get("defender_name").is_none());
    let (_, hp) = incoming(
        &mut session,
        &cfg,
        &[0xA1, 0, 0, 0x49, 0x41, 0, 200, 0, 150],
    );
    assert_eq!(hp["name"], "Alder");
    assert_eq!(hp["current_percent"], 75.0);
    let (_, map) = incoming(&mut session, &cfg, &[0xBF, 0, 6, 0, 8, 1]);
    assert_eq!(map["map_name"], "Trammel");
    let (_, removed) = incoming(&mut session, &cfg, &REMOVE);
    assert!(removed.get("name").is_none());
    assert!(removed.get("last_position").is_none());
}

#[test]
fn property_requests_use_single_or_batched_serials() {
    let mut cfg = config();
    let mut session = Inspector::default();

    for serial in 1..=18 {
        incoming(&mut session, &cfg, &[0xDC, 0, 0, 0, serial, 0x40, 0, 0, 3]);
    }

    cfg.game.version = [5, 0, 8, 0];
    let legacy = session.next_query(&cfg).unwrap().unwrap();
    assert_eq!(legacy.content.body, [0, 0x10, 0, 0, 0, 1]);

    cfg.game.version = [5, 0, 9, 0];
    let batch = session.next_query(&cfg).unwrap().unwrap();
    let serials: Vec<_> = (2u32..=17).flat_map(u32::to_be_bytes).collect();
    assert_eq!(batch.content.body, serials);

    let last = session.next_query(&cfg).unwrap().unwrap();
    assert_eq!(last.content.body, 18u32.to_be_bytes());
    assert!(session.next_query(&cfg).unwrap().is_none());
}

#[test]
fn automatic_queries_coalesce_revisions_and_cancel_stale_lookups() {
    let cfg = config();
    let mut session = Inspector::default();
    let rev = [0xDC, 0, 0, 0x49, 0x41, 0x40, 0, 0, 3];
    for _ in 0..3 {
        incoming(&mut session, &cfg, &MOVING);
        incoming(&mut session, &cfg, &rev);
    }
    let request = session.next_query(&cfg).unwrap().unwrap();
    assert_eq!(request.metadata.packet_name, "QUERY_PROPERTIES");
    assert_eq!(request.content.body, [0, 0, 0x49, 0x41]);
    incoming(&mut session, &cfg, &properties(18753, 1050045, " \tAsh\t "));
    incoming(&mut session, &cfg, &rev);
    assert!(session.next_query(&cfg).unwrap().is_none());
    incoming(&mut session, &cfg, &REMOVE);
    incoming(&mut session, &cfg, &MOVING);
    assert_eq!(
        session
            .next_query(&cfg)
            .unwrap()
            .unwrap()
            .metadata
            .packet_name,
        "NAME_REQUEST"
    );
    incoming(&mut session, &cfg, &MOVING);
    assert!(session.next_query(&cfg).unwrap().is_none());
    incoming(&mut session, &cfg, &rev);
    incoming(&mut session, &cfg, &REMOVE);
    assert!(session.next_query(&cfg).unwrap().is_none());
}

#[test]
fn flags_follow_profile_and_unknown_bodies_keep_wire_numbers() {
    let mut cfg = config();
    let mut data = MOVING;
    data[5..7].fill(0xff);
    data[12] = 0x82;
    data[15] = 0xC4;
    for (version, bit) in [([6, 0, 14, 4], "POISONED"), ([7, 0, 115, 0], "FLYING")] {
        cfg.game.version = version;
        let (pkt, v) = incoming(&mut Inspector::default(), &cfg, &data);
        assert_eq!(v["body"], 65535);
        assert!(v.get("body_name").is_none());
        assert_eq!(v["flags"], format!("0xC4: {bit} | WAR_MODE | HIDDEN"));
        assert_eq!(v["direction"], "EAST");
        assert_eq!(v["running"], true);
        assert_eq!(pkt.metadata.offsets_info["flags"].offset, 14);
    }
}

#[test]
fn client_assets_and_nested_localized_properties() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config();
    let mut bytes = vec![0; 6];
    for (id, text) in [(1234u32, "~1_COUNT~ ~2_NAME~"), (1235, "apples")] {
        bytes.extend(id.to_le_bytes());
        bytes.push(0);
        bytes.extend((text.len() as u16).to_le_bytes());
        bytes.extend(text.as_bytes());
    }
    fs::write(dir.path().join("Cliloc.ENU"), bytes).unwrap();
    fs::write(dir.path().join("mobtypes.txt"), "900 ANIMAL 0\n").unwrap();
    let mut tiles = vec![0; 512 * (4 + 32 * 30) + 4 + 32 * 41];
    let start = tiles.len() - 20;
    tiles[start..start + 5].copy_from_slice(b"apple");
    fs::write(dir.path().join("TileData.mul"), tiles).unwrap();
    let mut session = Inspector::new(super::Catalog::load(dir.path(), cfg.game.version).into());
    let mut item = vec![0xF3, 0, 1, 0, 0x40, 0, 0, 1, 0, 31];
    item.resize(26, 0);
    let (_, json) = incoming(&mut session, &cfg, &item);
    assert_eq!(json["graphic_name"], "apple");
    assert_eq!(json["object_type"], 0);
    let (_, opl) = incoming(
        &mut session,
        &cfg,
        &properties(0x40000001, 1234, "3\t#1235"),
    );
    assert_eq!(opl["properties"][0]["text"], "3 apples");
    let (packet, removed) = incoming(&mut session, &cfg, &[0x1D, 0x40, 0, 0, 1]);
    assert_eq!(removed["name"], "3 apples");
    assert_eq!(removed["object_type"], "Item");
    assert_eq!(removed["graphic_name"], "apple");
    assert_eq!(packet.metadata.offsets_info.len(), 2);
    let mut data = MOVING;
    data[5..7].copy_from_slice(&900u16.to_be_bytes());
    assert_eq!(
        incoming(&mut session, &cfg, &data).1["object_type"],
        "Animal"
    );
}

#[test]
fn world_distance_requires_a_known_position_and_the_same_map() {
    let cfg = config();
    let mut session = Inspector::default();
    incoming(&mut session, &cfg, &[0xBF, 0, 6, 0, 8, 1]);
    let mut login = vec![0x1B, 0, 0, 0, 42, 0, 0, 0, 0, 1, 144, 6, 59, 6, 54];
    login.resize(37, 0);
    let (_, me) = incoming(&mut session, &cfg, &login);
    assert_eq!(me["is_self"], true);
    let (_, dog) = incoming(&mut session, &cfg, &MOVING);
    assert_eq!(dog["distance_tiles"], 5);
    assert_eq!(dog["map_name"], "Trammel");
    let mut item = vec![0x25, 0x40, 0, 0, 2, 0x0E, 0xED];
    item.resize(21, 0);
    let (_, bag) = incoming(&mut session, &cfg, &item);
    assert!(bag["item"].get("distance_tiles").is_none());
    incoming(&mut session, &cfg, &[0xBF, 0, 6, 0, 8, 2]);
    let (_, moved) = incoming(&mut session, &cfg, &MOVING);
    assert_eq!(moved["map_name"], "Ilshenar");
    assert!(moved.get("distance_tiles").is_none());
}

#[test]
fn play_character_uses_a_dotted_ip_and_preserves_wire_offsets_and_unknown_bits() {
    let cfg = config();
    let mut frame = vec![0x5D];
    frame.resize(73, 0);
    frame[37..41].copy_from_slice(&0x8000003Fu32.to_be_bytes());
    frame[69..].copy_from_slice(&[192, 0, 2, 1]);
    let packet = protocol::decode(&frame, PacketType::Outgoing, &cfg).unwrap();
    let mut fields: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(fields["client_ip"], "192.0.2.1");
    assert_eq!(
        fields["client_flags"],
        "0x8000003F: FELUCCA | TRAMMEL | ILSHENAR | MALAS | TOKUNO | TER_MUR | UNKNOWN_0x80000000"
    );
    assert!(fields.get("padding").is_none());
    assert_eq!(packet.metadata.offsets_info["client_ip"].offset, 68);
    assert_eq!(packet.metadata.offsets_info["client_flags"].size, 4);
    assert_eq!(protocol::encode(frame[0], &fields, &cfg).unwrap(), frame);
    fields["client_flags"] = json!(0x8000003Fu32);
    fields["client_ip"] = json!(0xC0000201u32);
    assert_eq!(protocol::encode(frame[0], &fields, &cfg).unwrap(), frame);
    fields["client_ip"] = json!("256.0.0.1");
    assert!(protocol::encode(frame[0], &fields, &cfg).is_err());
}

#[test]
fn feature_masks_keep_their_width_and_do_not_use_client_map_flags() {
    let mut cfg = config();
    let mut session = Inspector::default();
    let (packet, features) = incoming(&mut session, &cfg, &[0xB9, 0, 0x7F, 0x82, 0xDF]);
    assert_eq!(
        features["flags"],
        "0x007F82DF: T2A | UOR | UOTD | LBR | AOS | SE | ML | NINTH_AGE | LIVE_ACCOUNT | SA | HS | GOTHIC | RUSTIC | JUNGLE | SHADOWGUARD | TOL"
    );
    assert_eq!(packet.metadata.offsets_info["flags"].size, 4);
    cfg.game.version = [5, 0, 0, 0];
    let (packet, legacy) = incoming(&mut session, &cfg, &[0xB9, 0x80, 1]);
    assert_eq!(legacy["flags"], "0x8001: T2A | LIVE_ACCOUNT");
    assert_eq!(packet.metadata.offsets_info["flags"].size, 2);
}

#[test]
fn health_indicators_distinguish_toggles_from_poison_levels() {
    let cfg = config();
    for opcode in [0x16, 0x17] {
        let frame = [opcode, 0, 18, 0, 0, 0, 1, 0, 3, 0, 2, 0, 0, 2, 1, 0, 1, 3];
        let (packet, v) = incoming(&mut Inspector::default(), &cfg, &frame);
        assert_eq!(v["bars"][0]["value"], false);
        assert!(
            v["bars"][0]["description"]
                .as_str()
                .unwrap()
                .contains("invulnerability")
        );
        assert_eq!(v["bars"][1]["value"], true);
        assert_eq!(v["bars"][2]["value"], 3);
        assert_eq!(packet.metadata.offsets_info["bars/0/value"].offset, 8);
        assert!(
            !packet
                .metadata
                .offsets_info
                .contains_key("bars/0/description")
        );
    }
}

#[test]
fn hue_names_and_directions_refer_to_the_right_nested_bytes() {
    let cfg = config();
    let dir = tempfile::tempdir().unwrap();
    let mut hues = vec![0; 126 * 708];
    let name = 125 * 708 + 4 + 88 + 68;
    hues[name..name + 13].copy_from_slice(b"SkinHue #1001");
    fs::write(dir.path().join("hues.mul"), hues).unwrap();
    let mut session = Inspector::new(super::Catalog::load(dir.path(), cfg.game.version).into());
    let mut body = MOVING[1..].to_vec();
    body[11] = 3;
    body[12..14].copy_from_slice(&33770u16.to_be_bytes());
    body.extend([0x40, 0, 0, 3, 0x0E, 0x75, 21, 0, 0, 0, 0, 0, 0]);
    let frame = protocol::frame(0x78, true, &body).unwrap();
    let (packet, v) = incoming(&mut session, &cfg, &frame);
    assert_eq!(v["mobile"]["direction"], "SOUTH_EAST");
    assert!(v["mobile"].get("direction_name").is_none());
    assert_eq!(v["mobile"]["hue"], 33770);
    assert_eq!(
        v["mobile"]["hue_name"],
        "Skin tone (palette 1002, partial tint)"
    );
    assert_eq!(v["equipment"][0]["hue_name"], "Default (no tint)");
    let offsets = packet.metadata.offsets_info;
    assert_eq!(offsets["mobile/direction"].offset, 11);
    assert_eq!(offsets["mobile/hue_name"].offset, 12);
    assert_eq!(offsets["equipment/0/hue_name"].offset, 23);
}

#[test]
fn world_item_offsets_are_not_compass_directions() {
    let cfg = config();
    let item = [
        0xF3, 0, 1, 0, 0x40, 0, 0, 3, 0x0e, 0xec, 1, 0, 1, 0, 1, 6, 82, 6, 47, 4, 43, 0, 0, 0xa0,
        0, 0,
    ];
    let (packet, v) = incoming(&mut Inspector::default(), &cfg, &item);
    assert!(v.get("direction").is_none());
    assert_eq!(v["graphic_offset"], 1);
    assert_eq!(v["graphic_name"], "gold coin");
    assert_eq!(v["light_name"], "EMPTY");
    assert_eq!(v["flags"], "0xA0: MOVABLE | HIDDEN");
    assert_eq!(v["reserved"], 0);
    assert_eq!(packet.metadata.offsets_info["amount"].offset, 10);
    assert_eq!(packet.metadata.offsets_info["amount_copy"].offset, 12);
    assert_eq!(packet.metadata.offsets_info["reserved"].size, 2);
}

#[test]
fn map_patches_keeps_the_subcommand_in_the_body_and_the_opcode_in_metadata() {
    let cfg = config();
    let mut body = vec![0, 0x18, 0, 0, 0, 4];
    body.resize(38, 0);
    let frame = protocol::frame(0xBF, true, &body).unwrap();
    let (packet, v) = incoming(&mut Inspector::default(), &cfg, &frame);
    assert_eq!(u8::try_from(&packet.metadata.opcode).unwrap(), 0xBF);
    assert_eq!(packet.content.body, body);
    assert!(v.get("opcode").is_none());
    assert_eq!(v["command"], 24);
    assert_eq!(v["command_name"], "MAP_PATCHES");
    assert_eq!(v["maps"][0]["map_name"], "Felucca");
    assert_eq!(v["maps"][3]["map_name"], "Malas");
    for key in ["command", "command_name"] {
        let span = &packet.metadata.offsets_info[key];
        assert_eq!((span.offset, span.size), (0, 2));
    }
}

#[test]
fn booleans_round_trip_while_counters_and_unrecognized_values_stay_numeric() {
    let cfg = config();
    for (frame, key, value) in [
        (vec![0x72, 1, 0, 0x32, 0], "enabled", json!(true)),
        (vec![0x72, 0, 0, 0x32, 0], "enabled", json!(false)),
        (vec![0x72, 2, 0, 0x32, 0], "enabled", json!(2)),
        (vec![0xBF, 0, 6, 0, 7, 1], "right_click", json!(true)),
        (
            vec![0x6F, 0, 12, 2, 0x40, 0, 0, 3, 0, 0, 0, 1],
            "accepted",
            json!(true),
        ),
    ] {
        let packet = protocol::decode(&frame, PacketType::Outgoing, &cfg).unwrap();
        let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(fields[key], value);
        assert_eq!(protocol::encode(frame[0], &fields, &cfg).unwrap(), frame);
    }
    let (_, animation) = incoming(
        &mut Inspector::default(),
        &cfg,
        &[0x6E, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 1, 0, 1],
    );
    assert_eq!(animation["repeats"], 1);
    assert_eq!(animation["reverse"], true);
    assert_eq!(animation["repeat"], false);
}

#[test]
fn effect_serials_preserve_zero_for_locations_and_identify_known_targets() {
    let cfg = config();
    let mut session = Inspector::default();
    let mut frame = [0; 36];
    frame[0] = 0xC0;
    frame[1] = 2;
    frame[10..12].copy_from_slice(&0x3728u16.to_be_bytes());
    frame[23] = 13;
    frame[26] = 1;
    let (packet, location) = incoming(&mut session, &cfg, &frame);
    assert_eq!(location["kind_name"], "Location");
    assert!(
        location["description"]
            .as_str()
            .unwrap()
            .contains("coordinates")
    );
    assert_eq!(location["source"], 0);
    assert_eq!(location["target"], 0);
    assert_eq!(location["fixed_direction"], true);
    assert_eq!(location["graphic_name"], "smoke");
    assert_eq!(location["render_mode_name"], "Normal");
    assert_eq!(location["duration_ticks"], 13);
    assert_eq!(location["classicuo_duration_ms"], 650);
    let spans = packet.metadata.offsets_info;
    assert_eq!(spans["classicuo_duration_ms"].offset, 22);
    assert_eq!(spans["target_hex"].offset, 5);
    assert_eq!(spans["target_hex"].size, 4);
    assert_eq!(spans["graphic_name"].offset, 9);
    assert_eq!(spans["render_mode_name"].offset, 31);

    incoming(&mut session, &cfg, &mobile_name("Alder"));
    frame[1] = 0;
    frame[2..6].copy_from_slice(&1u32.to_be_bytes());
    frame[6..10].copy_from_slice(&18753u32.to_be_bytes());
    let (packet, moving) = incoming(&mut session, &cfg, &frame);
    assert_eq!(moving["source"], 1);
    assert_eq!(moving["target"], 18753);
    assert_eq!(moving["target_hex"], "0x00004941");
    assert_eq!(moving["target_name"], "Alder");
    assert!(!packet.metadata.offsets_info.contains_key("target_name"));
    assert!(moving.get("description").is_none());
    frame[1] = 1;
    let (_, lightning) = incoming(&mut session, &cfg, &frame);
    assert!(lightning.get("classicuo_duration_ms").is_none());
    frame[1] = 3;
    frame[23] = 0;
    let (_, untimed) = incoming(&mut session, &cfg, &frame);
    assert_eq!(untimed["duration_description"], "No timeout in ClassicUO");
    assert!(untimed.get("classicuo_duration_ms").is_none());
}

#[test]
fn animation_actions_depend_on_the_kind_and_preserve_unknown_values() {
    let cfg = config();
    let mut session = Inspector::default();
    incoming(&mut session, &cfg, &mobile_name("Barika"));
    let mut frame = [0xE2, 0, 0, 0x49, 0x41, 0, 5, 0, 0, 30];
    let (packet, idle) = incoming(&mut session, &cfg, &frame);
    assert_eq!(idle["name"], "Barika");
    assert_eq!(idle["kind_name"], "Fidget");
    assert_eq!(idle["action"], 0);
    assert!(idle.get("action_name").is_none());
    assert!(idle["description"].as_str().unwrap().contains("Idle"));
    assert!(idle.get("variant_name").is_none());
    assert!(idle.get("delay").is_none());
    assert_eq!(idle["animation_mode"], 30);
    assert_eq!(packet.metadata.offsets_info["kind_name"].offset, 4);
    for (kind, action, label) in [
        (7, 0, "Bow"),
        (7, 1, "Salute"),
        (11, 0, "CastDirected"),
        (11, 2, "CastArea"),
    ] {
        frame[6] = kind;
        frame[8] = action;
        let (packet, value) = incoming(&mut session, &cfg, &frame);
        assert_eq!(value["action_name"], label);
        assert_eq!(packet.metadata.offsets_info["action_name"].offset, 6);
        assert_eq!(packet.metadata.offsets_info["action_name"].size, 2);
    }
    frame[6] = 123;
    let (_, unknown) = incoming(&mut session, &cfg, &frame);
    assert_eq!(unknown["kind"], 123);
    assert_eq!(unknown["action"], 2);
    assert!(unknown.get("action_name").is_none());
    assert!(unknown.get("kind_name").is_none());
}

#[test]
fn idle_mode_depends_on_the_mobile_model_and_is_not_a_delay() {
    let cfg = config();
    let mut session = Inspector::default();
    incoming(&mut session, &cfg, &MOVING);
    for (mode, variant) in [(55, "Fidget2"), (56, "Eat"), (57, "Fidget1")] {
        let frame = [0xE2, 0, 0, 0x49, 0x41, 0, 5, 0, 0, mode];
        let (packet, idle) = incoming(&mut session, &cfg, &frame);
        assert_eq!(idle["variant_name"], variant);
        assert_eq!(idle["animation_mode"], mode);
        let span = &packet.metadata.offsets_info["variant_name"];
        assert_eq!((span.offset, span.size), (8, 1));
    }
    let mut human = MOVING;
    human[5..7].copy_from_slice(&400u16.to_be_bytes());
    incoming(&mut session, &cfg, &human);
    let frame = [0xE2, 0, 0, 0x49, 0x41, 0, 5, 0, 0, 56];
    let (_, idle) = incoming(&mut session, &cfg, &frame);
    assert_eq!(idle["variant_name"], "Fidget1");
    incoming(&mut session, &cfg, &REMOVE);
    let (_, unknown) = incoming(&mut session, &cfg, &frame);
    assert!(unknown.get("variant_name").is_none());
}

#[test]
fn property_templates_keep_their_ids_and_individual_argument_byte_ranges() {
    let cfg = config();
    let mut session = Inspector::default();
    let frame = properties(0x401EAB15, 1072241, "8\t125\t24\t550");
    let (packet, v) = incoming(&mut session, &cfg, &frame);
    assert_eq!(v["property_list_marker"], 1);
    assert_eq!(v["properties_hash"], 3);
    let p = &v["properties"][0];
    assert_eq!(p["localized_text_id"], 1072241);
    assert_eq!(p["arguments_bytes"], 24);
    assert_eq!(p["text"], "Contents: 8/125 items, 24/550 stones");
    assert_eq!(
        p["arguments"],
        json!({
            "items": 8, "max_items": 125, "weight_stones": 24, "max_weight_stones": 550
        })
    );
    for (field, start, size) in [
        ("items", 18, 2),
        ("max_items", 22, 6),
        ("weight_stones", 30, 4),
        ("max_weight_stones", 36, 6),
    ] {
        let span = &packet.metadata.offsets_info[&format!("properties/0/arguments/{field}")];
        assert_eq!((span.offset, span.size), (start, size));
    }
    for (id, value) in [(1072788, 1), (1072789, 27)] {
        let (_, v) = incoming(&mut session, &cfg, &properties(1, id, &value.to_string()));
        assert_eq!(v["properties"][0]["arguments"]["weight_stones"], value);
    }
    let (_, v) = incoming(&mut session, &cfg, &properties(1, 1072241, "8\tmany"));
    assert_eq!(v["properties"][0]["arguments"], json!(["8", "many"]));
    let (_, v) = incoming(&mut session, &cfg, &properties(1, 1024097, ""));
    assert_eq!(v["properties"][0]["arguments"], json!([]));
}

#[test]
fn unnamed_arguments_preserve_utf16_boundaries_and_empty_name_prefixes() {
    let cfg = config();
    let mut session = Inspector::default();
    let (packet, v) = incoming(
        &mut session,
        &cfg,
        &properties(18753, 1050045, "\tA🌳\t the brave"),
    );
    assert_eq!(v["name"], "A🌳");
    assert_eq!(
        v["properties"][0]["arguments"],
        json!(["", "A🌳", " the brave"])
    );
    let spans = packet.metadata.offsets_info;
    assert_eq!(spans["properties/0/arguments/1"].size, 6);
    assert_eq!(spans["properties/0/arguments/2"].offset, 28);
}

#[test]
fn play_sound_resolves_sparse_uop_ids_and_keeps_sound_and_mode_spans() {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;
    let cfg = config();
    let dir = tempfile::tempdir().unwrap();
    // A one-entry archive. The key is for build/soundlegacymul/00000241.dat.
    let mut name = [0; 40];
    name[..8].copy_from_slice(b"test.wav");
    let mut compressor = ZlibEncoder::new(Vec::new(), Compression::fast());
    compressor.write_all(&name).unwrap();
    let compressed = compressor.finish().unwrap();
    for (encoding, bytes) in [(0u16, name.as_slice()), (1, compressed.as_slice())] {
        let mut archive = b"MYP\0".to_vec();
        archive.resize(12, 0);
        archive.extend(40u64.to_le_bytes());
        archive.resize(40, 0);
        archive.extend(1u32.to_le_bytes());
        archive.extend(0u64.to_le_bytes());
        archive.extend(86u64.to_le_bytes());
        archive.extend(12u32.to_le_bytes());
        archive.extend((bytes.len() as u32).to_le_bytes());
        archive.extend(40u32.to_le_bytes());
        archive.extend(0x3074387A3A9741C2u64.to_le_bytes());
        archive.extend(0u32.to_le_bytes());
        archive.extend(encoding.to_le_bytes());
        archive.extend([0; 12]);
        archive.extend(bytes);
        fs::write(dir.path().join("soundLegacyMUL.uop"), archive).unwrap();
        let mut session = Inspector::new(super::Catalog::load(dir.path(), cfg.game.version).into());
        let frame = [0x54, 1, 0, 241, 0, 0, 6, 50, 6, 57, 0, 20];
        let (packet, v) = incoming(&mut session, &cfg, &frame);
        assert_eq!(v["playback_mode"], "PLAY_ONCE");
        assert_eq!(v["sound"], 241);
        assert_eq!(v["sound_name"], "test.wav");
        assert!(v.get("flags").is_none());
        let spans = packet.metadata.offsets_info;
        assert_eq!(
            (spans["playback_mode"].offset, spans["playback_mode"].size),
            (0, 1)
        );
        assert_eq!(
            (spans["sound_name"].offset, spans["sound_name"].size),
            (1, 2)
        );
    }
}

#[test]
fn sound_index_and_aliases_survive_a_corrupt_uop_and_unknown_modes() {
    let cfg = config();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("SoundLegacyMUL.uop"), b"MYP\0").unwrap();
    let mut data = b"bell.wav".to_vec();
    data.resize(40, 0);
    fs::write(dir.path().join("Sound.mul"), data).unwrap();
    fs::write(
        dir.path().join("soundidx.mul"),
        [0, 0, 0, 0, 40, 0, 0, 0, 0, 0, 0, 0],
    )
    .unwrap();
    fs::write(dir.path().join("Sound.def"), "1 {0} 0\n2 {-1} 0\n").unwrap();
    let mut session = Inspector::new(super::Catalog::load(dir.path(), cfg.game.version).into());
    let mut frame = [0x54, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    let (_, v) = incoming(&mut session, &cfg, &frame);
    assert_eq!(v["sound_name"], "bell.wav");
    assert_eq!(v["playback_mode"], "QUIET_REPEAT");
    frame[1] = 128;
    frame[3] = 2;
    let (_, v) = incoming(&mut session, &cfg, &frame);
    assert_eq!(v["playback_mode"], 128);
    assert!(v.get("sound_name").is_none());
}

#[test]
fn outgoing_labels_round_trip_without_changing_request_bytes() {
    let cfg = config();
    for (frame, key, expected) in [
        (vec![2, 0x82, 42, 0, 0, 0, 0], "direction", "EAST"),
        (vec![0x3A, 0, 6, 0, 25, 2], "skill_name", "Magery"),
        (
            vec![0x34, 0xed, 0xed, 0xed, 0xed, 4, 0, 0, 0, 1],
            "query_name",
            "Status",
        ),
    ] {
        let packet = protocol::decode(&frame, PacketType::Outgoing, &cfg).unwrap();
        let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert_eq!(fields[key], expected);
        assert_eq!(protocol::encode(frame[0], &fields, &cfg).unwrap(), frame);
    }
}

#[test]
fn activity_relocation_is_public_and_ability_resets_are_quiet() {
    use crate::client::ProcessorPlugin;
    let cfg = config();
    let mut session = Inspector::default();
    let source = crate::plugins::games::uo::game::Processors
        .activity_source()
        .unwrap();
    let mut read = |frame: &[u8]| {
        let packet = incoming(&mut session, &cfg, frame).0;
        let events = source(&packet).events;
        for event in &events {
            assert!(packet.field_bits(&event.path).is_some());
        }
        events
    };
    let mut mobile = MOVING[1..].to_vec();
    mobile.extend([0; 4]);
    assert_eq!(
        read(&protocol::frame(0x78, true, &mobile).unwrap())[0].kind,
        "APPEARED"
    );
    mobile[6..8].copy_from_slice(&2200u16.to_be_bytes());
    let full = protocol::frame(0x78, true, &mobile).unwrap();
    let event = &read(&full)[0];
    assert_eq!(event.kind, "RELOCATED");
    assert!(!event.object_only && event.text.contains("(1598, 1595) → (2200, 1595, 20)"));
    assert!(read(&full).is_empty());
    let mut toggle = [0xBF, 0, 8, 0, 0x25, 1, 0x91, 0];
    assert!(read(&toggle).is_empty());
    toggle[7] = 1;
    let on = &read(&toggle)[0];
    assert_eq!(on.kind, "ABILITY_ON");
    assert!(on.text.contains("Honorable Execution"));
    assert!(read(&toggle).is_empty());
    toggle[7] = 0;
    assert_eq!(read(&toggle)[0].kind, "ABILITY_OFF");
    assert!(read(&toggle).is_empty());
}

#[test]
fn activity_vitals_and_status_bars_keep_the_mobile_and_each_wire_value() {
    use crate::client::ProcessorPlugin;
    let cfg = config();
    let mut session = Inspector::default();
    let source = crate::plugins::games::uo::game::Processors
        .activity_source()
        .unwrap();
    incoming(&mut session, &cfg, &MOVING);
    for (op, kind) in [(0xA1, "HITS"), (0xA2, "MANA"), (0xA3, "STAMINA")] {
        let packet = incoming(&mut session, &cfg, &[op, 0, 0, 0x49, 0x41, 0, 70, 0, 53]).0;
        let result = source(&packet);
        let change = &result.events[0];
        assert_eq!(change.kind, kind);
        assert!(change.text.contains("53/70"));
        assert_eq!(change.group.as_ref().unwrap().subject, 18753);
        assert_eq!(packet.field_bits(&change.path), Some(48..64));
    }
    let frame = protocol::frame(0x17, true, &[0, 0, 0x49, 0x41, 0, 2, 0, 1, 3, 0, 2, 1]).unwrap();
    let packet = incoming(&mut session, &cfg, &frame).0;
    let result = source(&packet);
    assert_eq!(result.events.len(), 2);
    assert!(result.events[0].text.contains("Poison 3"));
    assert!(result.events[1].text.contains("Yellow bar true"));
    for (i, event) in result.events.iter().enumerate() {
        assert_eq!(event.path, format!("bars/{i}/value"));
        assert!(packet.field_bits(&event.path).is_some());
        assert_eq!(event.group.as_ref().unwrap().subject, 18753);
    }
}
