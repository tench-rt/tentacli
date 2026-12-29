use super::fixtures::{building, entities, frame, miner, mining_world, player, unit_data};
use super::network::PacketReader;
use super::opcodes::{Framework, Opcode};
use super::{MindustryPlugin, Processors};
use crate::client::SharedContext;
use crate::client::prelude::*;
use serde_json::Value;

#[test]
fn mindustry_frames_keep_headers_out_of_the_body() {
    // Two coalesced TCP frames. Only the first one is consumed.
    let mut buffer = vec![
        0,
        6,
        0xfe,
        4,
        0,
        0,
        0,
        42,
        0,
        4,
        Opcode::CONNECT_CONFIRM,
        0,
        0,
        0,
    ];
    let mut reader = PacketReader;
    let ctx = CtxMap::default();
    for length in 0..8 {
        let err = reader.read(&mut buffer[..length], &ctx).unwrap_err();
        assert!(reader.is_incomplete(&err));
    }
    let packet = reader.read(&mut buffer, &ctx).unwrap();
    assert!(matches!(
        packet.metadata.opcode,
        PacketOpcode::U16(Framework::REGISTER_TCP)
    ));
    assert_eq!(packet.content.body, 42i32.to_be_bytes());
    assert_eq!(packet.metadata.packet_size, 8);
    let next = reader.read(&mut buffer[8..], &ctx).unwrap();
    assert_eq!(next.metadata.packet_name, "CONNECT_CONFIRM");
    assert!(next.content.body.is_empty());
}

#[test]
fn mindustry_build_160_9_opcode_table_includes_overloads() {
    assert_eq!(Opcode::ALL, (0..=172u8).collect::<Vec<_>>());
    assert_eq!(Opcode::ENTITY_SNAPSHOT, 49);
    assert_eq!(Opcode::SEND_MESSAGE_2, 107);
    assert_eq!(Opcode::STATE_SNAPSHOT, 141);
    assert_eq!(Opcode::WORLD_DATA_BEGIN, 172);
}

async fn context() -> anyhow::Result<SharedContext> {
    let ctx = SharedContext::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut *ctx.write().await)?;
    }
    Ok(ctx)
}

async fn process(ctx: &SharedContext, mut wire: Vec<u8>) -> anyhow::Result<Packet> {
    let mut packet = PacketReader.read(&mut wire, &*ctx.read().await)?;
    for mut processor in Processors.get_processors() {
        for out in processor
            .process(&mut packet, ctx.clone())
            .await?
            .unwrap_or_default()
        {
            if let HandlerOutput::Requests(requests) = out {
                for request in requests {
                    if let Request::SetContext(Some(update)) = request {
                        update(&mut *ctx.write().await);
                    }
                }
            }
        }
    }
    for (field, offset) in &packet.metadata.offsets_info {
        assert!(
            offset.offset + offset.size <= packet.content.body.len(),
            "{field}"
        );
    }
    Ok(packet)
}

#[test]
fn mindustry_routes_each_rpc_to_one_domain_and_excludes_technical_activity() -> anyhow::Result<()> {
    let mut processors = Processors.get_processors();
    let ctx = CtxMap::new();
    let collect = Processors.activity_source().unwrap();
    for &id in Opcode::ALL {
        let opcode = PacketOpcode::U8(id);
        let mut count = 0;
        for processor in &mut processors {
            count += processor.get_handlers(&opcode, &ctx)?.len();
        }
        let name = Opcode::get_opcode_name(id).unwrap();
        // Asset transfers are handled as STREAM_CHUNK records. The remaining
        // exclusions are requests emitted by the client, never server replies.
        let no_incoming_route = matches!(
            id,
            Opcode::ASSET_STREAM
                | Opcode::TEXTURE_STREAM
                | Opcode::ASSET_REQUIREMENT_STREAM
                | Opcode::CONNECT_PACKET
                | Opcode::CONNECT_CONFIRM
                | Opcode::CLIENT_SNAPSHOT
                | Opcode::REQUEST_ASSETS
                | Opcode::REQUEST_BLOCK_SNAPSHOT
                | Opcode::REQUEST_WORLD
                | Opcode::REQUEST_DEBUG_STATUS
        );
        assert_eq!(count, usize::from(!no_incoming_route), "Routes for {name}");
        let mut packet = Packet::default();
        packet.set_opcode(opcode);
        packet.set_packet_name(name.into());
        packet.set_json("{}".into());
        let projected = collect(&packet);
        let technical = matches!(
            id,
            Opcode::STREAM_BEGIN
                | Opcode::STREAM_CHUNK
                | Opcode::CONNECT_PACKET
                | Opcode::CONNECT_CONFIRM
                | Opcode::ASSET_REQUIREMENT_STREAM
                | Opcode::ASSET_STREAM
                | Opcode::TEXTURE_STREAM
                | Opcode::CONNECT
                | Opcode::PING
                | Opcode::PING_RESPONSE
                | Opcode::REQUEST_ASSETS
                | Opcode::REQUEST_DEBUG_STATUS
                | Opcode::REQUEST_WORLD
                | Opcode::REQUEST_BLOCK_SNAPSHOT
                | Opcode::DEBUG_STATUS_CLIENT
                | Opcode::DEBUG_STATUS_CLIENT_UNRELIABLE
                | Opcode::CLIENT_SNAPSHOT
        );
        if technical {
            assert!(projected.events.is_empty(), "{name}");
        } else {
            assert!(
                !projected.events.is_empty() || projected.traffic.is_some(),
                "{name}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_empty_notifications_keep_their_opcode_and_activity() -> anyhow::Result<()> {
    let ctx = context().await?;
    let collect = Processors.activity_source().unwrap();
    // Generated CallPacket.write emits no payload for these notifications.
    // The TCP size, opcode and compression byte all stay outside the body.
    for id in [
        Opcode::CLEAR_OBJECTIVES,
        Opcode::HIDE_HUD_TEXT,
        Opcode::SECTOR_CAPTURE,
    ] {
        let packet = process(&ctx, frame(id, &[])).await?;
        assert_eq!(u8::try_from(&packet.metadata.opcode)?, id);
        assert!(packet.content.body.is_empty());
        assert!(packet.metadata.offsets_info.is_empty());
        assert_eq!(
            serde_json::from_str::<Value>(&packet.content.json)?,
            serde_json::json!({})
        );
        assert_eq!(collect(&packet).events.len(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_java_names_preserve_offsets_across_entity_boundaries() -> anyhow::Result<()> {
    let ctx = context().await?;
    let first = player(3, Some("Кот 🚀"), 4.);
    let second = player(7, Some("Nova"), 12.);
    let packet = process(&ctx, entities(&[first.clone(), second.clone()])).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(data["entities"][0]["name"], "Кот 🚀");
    let start = 4 + first.len();
    assert_eq!(
        packet.field_bits("entities/1/object_id"),
        Some(start * 8..(start + 4) * 8)
    );
    let x = start + second.len() - 8;
    assert_eq!(packet.field_bits("entities/1/x"), Some(x * 8..(x + 4) * 8));
    let events = Processors.activity_source().unwrap()(&packet).events;
    assert_eq!(events[0].objects, [3]);
    assert_eq!(events[1].objects, [7]);
    assert_eq!(events[1].path, "entities/1/object_id");
    let source = Processors.object_source().unwrap();
    assert_eq!(source.selected_id(&data, &events[1].path), Some(7));
    assert_eq!(source.references(&data), [3, 7]);
    // A truncated second player must not publish the first half of a bad batch.
    let modified = player(3, Some("changed"), 8.);
    assert!(
        process(&ctx, entities(&[modified, second[..12].to_vec()]))
            .await
            .is_err()
    );
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 3).unwrap()["name"],
        "Кот 🚀"
    );
    Ok(())
}

#[tokio::test]
async fn mindustry_tile_health_and_inventory_are_scoped_to_the_building() -> anyhow::Result<()> {
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    let id = super::objects::building_id(7);
    process(&ctx, entities(&[player(7, Some("Nova"), 4.)])).await?;
    process(&ctx, building(7, 2)).await?;
    let mut health = 4u32.to_be_bytes().to_vec();
    for (tile, hp) in [(7u32, 110.0f32), (9, 45.)] {
        health.extend(tile.to_be_bytes());
        health.extend(hp.to_be_bytes());
    }
    let packet = process(&ctx, frame(Opcode::BUILD_HEALTH_UPDATE, &health)).await?;
    assert_eq!(packet.field_bits("buildings/1/health"), Some(128..160));
    assert_eq!(
        Processors.activity_source().unwrap()(&packet).events[0].objects,
        [id]
    );
    let mut item = 7u32.to_be_bytes().to_vec();
    item.extend(0u16.to_be_bytes());
    item.extend(17i32.to_be_bytes());
    let packet = process(&ctx, frame(Opcode::SET_ITEM, &item)).await?;
    let event = Processors.activity_source().unwrap()(&packet)
        .events
        .remove(0);
    let stack = (source.list)(&*ctx.read().await)
        .into_iter()
        .find(|row| row.kind == "ItemStack")
        .unwrap();
    assert_eq!(event.objects, [id, stack.id]);
    assert_eq!(event.path, "amount");
    assert_eq!(packet.field_bits("amount"), Some(48..80));
    let object = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(object["items"][0]["amount"], 17);
    assert_eq!(object["health"], 110.);
    process(&ctx, frame(Opcode::BUILD_DESTROYED, &7u32.to_be_bytes())).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    assert!((source.inspect)(&*ctx.read().await, stack.id).is_none());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 7).unwrap()["name"],
        "Nova"
    );
    process(&ctx, frame(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn mindustry_sorter_selection_resolves_content_and_resets_on_replacement()
-> anyhow::Result<()> {
    use super::{objects::building_id, world::World};
    let ctx = context().await?;
    {
        let mut ctx = ctx.write().await;
        let content = &mut ctx.get_mut::<World>().unwrap().content;
        content.insert(0, vec!["copper".into(), "lead".into()]);
        content.insert(
            1,
            vec!["air".into(), "sorter".into(), "liquid-source".into()],
        );
        content.insert(4, vec!["water".into(), "slag".into()]);
    }
    let source = Processors.object_source().unwrap();
    let collect = Processors.activity_source().unwrap();
    let id = building_id(7);
    process(&ctx, building(7, 1)).await?;
    let mut config = 42i32.to_be_bytes().to_vec(); // Issuing player
    config.extend(7u32.to_be_bytes()); // Packed building position
    config.extend([5, 0, 0, 1]); // Content, item, lead
    let packet = process(&ctx, frame(Opcode::TILE_CONFIG, &config)).await?;
    let event = collect(&packet).events.remove(0);
    assert_eq!(event.kind, "CONFIG");
    assert!(event.text.contains("sorter") && event.text.contains("lead"));
    assert_eq!(event.objects, [id, 42]);
    assert_eq!(event.path, "config/content_id");
    assert_eq!(packet.field_bits(&event.path), Some(80..96));
    let object = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(object["selection_name"], "lead");
    assert!(object.get("player_id").is_none());
    // Repeated assignment does not duplicate the activity.
    let repeated = process(&ctx, frame(Opcode::TILE_CONFIG, &config)).await?;
    assert!(collect(&repeated).events.is_empty());
    config.truncate(8);
    config.push(0); // Clear selection
    let packet = process(&ctx, frame(Opcode::TILE_CONFIG, &config)).await?;
    assert_eq!(collect(&packet).events[0].path, "config/tag");
    assert_eq!(
        (source.inspect)(&*ctx.read().await, id).unwrap()["selection"],
        -1
    );
    let mut construct = 7u32.to_be_bytes().to_vec();
    construct.extend(2u16.to_be_bytes()); // Liquid source
    construct.extend([0; 5]); // No builder
    construct.extend([0, 1]); // Rotation, team
    construct.extend([5, 4, 0, 1]); // Same ID but in ContentType.liquid
    let packet = process(&ctx, frame(Opcode::CONSTRUCT_FINISH, &construct)).await?;
    assert_eq!(packet.field_bits("config/content_id"), Some(120..136));
    assert_eq!(
        (source.inspect)(&*ctx.read().await, id).unwrap()["selection_name"],
        "slag"
    );
    process(&ctx, building(7, 98)).await?;
    let object = (source.inspect)(&*ctx.read().await, id).unwrap();
    assert_eq!(object["name"], "Block 98 at (0, 7)");
    assert!(object.get("selection_name").is_none());
    Ok(())
}

#[tokio::test]
async fn mindustry_logic_value_follows_variable_channel_and_keeps_nested_offsets()
-> anyhow::Result<()> {
    use super::objects::building_id;
    let ctx = context().await?;
    let mut body = vec![1, 0, 3]; // Non-null channel of three UTF bytes
    body.extend(b"map");
    body.push(22); // Object array
    body.extend(3u32.to_be_bytes());
    body.push(12); // Building
    body.extend(99u32.to_be_bytes());
    body.push(17); // Unit
    body.extend(42u32.to_be_bytes());
    body.push(14); // Blob
    body.extend(3u32.to_be_bytes());
    body.extend([3, 5, 7]);
    let packet = process(&ctx, frame(Opcode::CLIENT_LOGIC_DATA_RELIABLE, &body)).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(data["value"]["elements"][1]["unit_id"], 42);
    assert_eq!(
        packet.field_bits("value/elements/1/unit_id"),
        Some(136..168)
    );
    assert_eq!(packet.field_bits("value/elements/2/bytes"), Some(208..232));
    assert!(data.get("extra_bytes").is_none());
    let event = Processors.activity_source().unwrap()(&packet)
        .events
        .remove(0);
    assert_eq!(event.objects, [building_id(99), 42]);
    body.pop();
    assert!(
        process(&ctx, frame(Opcode::CLIENT_LOGIC_DATA_RELIABLE, &body))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn mindustry_stream_budgets_and_fragments_are_checked_before_loading() -> anyhow::Result<()> {
    let ctx = context().await?;
    let mut begin = 7i32.to_be_bytes().to_vec();
    begin.extend(u32::MAX.to_be_bytes());
    begin.push(Opcode::WORLD_STREAM);
    assert!(
        process(&ctx, frame(Opcode::STREAM_BEGIN, &begin))
            .await
            .is_err()
    );
    begin[4..8].copy_from_slice(&3u32.to_be_bytes());
    process(&ctx, frame(Opcode::STREAM_BEGIN, &begin)).await?;
    assert!(
        process(&ctx, frame(Opcode::STREAM_BEGIN, &begin))
            .await
            .is_err()
    );
    let mut data = 7i32.to_be_bytes().to_vec();
    data.extend([0, 2, 1, 2]);
    process(&ctx, frame(Opcode::STREAM_CHUNK, &data)).await?;
    assert!(
        process(&ctx, frame(Opcode::STREAM_CHUNK, &data))
            .await
            .is_err()
    );
    process(&ctx, frame(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    assert!(
        process(&ctx, frame(Opcode::STREAM_CHUNK, &data))
            .await
            .is_err()
    );
    Ok(())
}

#[test]
fn mindustry_connect_is_private_and_never_appears_in_ten() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("observer.id");
    let login = super::connection::Identity::load(&path)?.login("Observer")?;
    let again = super::connection::Identity::load(&path)?.login("Observer")?;
    assert_eq!(login.outgoing_body()?, again.outgoing_body()?);
    let json: Value = serde_json::from_str(&login.content.json)?;
    for key in ["usid", "uuid", "checksum"] {
        assert_eq!(json[key], "[private]");
        let m = &login.metadata.offsets_info[key];
        assert!(
            login.content.body[m.offset..m.offset + m.size]
                .iter()
                .all(|&b| b == 0)
        );
    }
    let profile = MindustryPlugin::default().session_profile().unwrap();
    assert!(!(profile.allowed)(&login));
    Ok(())
}

#[test]
fn mindustry_terrain_rejects_runs_crossing_the_map_edge() -> anyhow::Result<()> {
    use super::{fields::Fields, world::Terrain};
    let floors = [0, 1, 0, 2, 1]; // Two copper cells on stone
    assert!(Terrain::read(&mut Fields::new(&floors), 1, 1).is_err());
    let mut terrain = Terrain::read(&mut Fields::new(&floors), 2, 1)?;
    assert!(terrain.blocks(1, 3, 0).is_err());
    assert!(terrain.tile_mut(u32::MAX).is_none());
    Ok(())
}

#[tokio::test]
async fn mindustry_mining_uses_the_target_even_when_the_payload_is_empty() -> anyhow::Result<()> {
    let ctx = context().await?;
    process(&ctx, mining_world()).await?;
    let source = Processors.object_source().unwrap();
    let collect = Processors.activity_source().unwrap();
    let copper = 1u32 << 16;
    let lead = 1u32; // Row 1, column 0
    process(&ctx, miner(copper, 0, 0)).await?;
    for id in [0, 679] {
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["mining"]["resource"], "copper");
        assert!(card.get("item").is_none() && card.get("cargo").is_none());
    }
    let packet = process(&ctx, miner(lead, 0, 0)).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let row = &data["entities"][0];
    assert_eq!(row["item"], 0); // Preserve the actual bytes of the empty stack.
    assert!(row.get("item_name").is_none());
    assert_eq!(row["mining"]["resource"], "lead");
    assert_eq!(row["mining"]["tile_y"], 1);
    assert_eq!(source.selected_id(&data, "entities/0/player_id"), Some(0));
    let event = collect(&packet).events.remove(0);
    assert_eq!(event.kind, "MINING");
    assert!(event.objects.contains(&679) && event.objects.contains(&0));
    assert!(event.text.contains("mining lead"));
    assert_eq!(event.path, "entities/0/mine_tile");
    let range = packet.field_bits(&event.path).unwrap();
    assert_eq!(
        packet.content.body[range.start / 8..range.end / 8],
        lead.to_be_bytes()
    );
    assert!(packet.field_bits("entities/0/mining/resource").is_none());
    assert!(
        (source.list)(&*ctx.read().await)
            .iter()
            .all(|obj| obj.name.contains("mining lead"))
    );

    process(&ctx, miner(lead, 0, 3)).await?;
    for id in [0, 679] {
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["mining"]["resource"], "lead");
        assert_eq!(card["cargo"]["name"], "copper");
        assert_eq!(card["cargo"]["amount"], 3);
    }
    let stopped = process(&ctx, miner(u32::MAX, 0, 0)).await?;
    assert!(collect(&stopped).events[0].text.contains("stopped mining"));
    for id in [0, 679] {
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert!(card.get("mining").is_none() && card.get("cargo").is_none());
    }
    process(&ctx, miner(copper, 0, 0)).await?;
    process(&ctx, entities(&[player(0, Some("Nova"), 8.)])).await?;
    assert!(
        (source.inspect)(&*ctx.read().await, 0)
            .unwrap()
            .get("mining")
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn mindustry_mining_follows_terrain_edits_and_map_replacement() -> anyhow::Result<()> {
    use super::world::World;
    let ctx = context().await?;
    process(&ctx, mining_world()).await?;
    let pos = (2u32 << 16) | 1;
    let target = |ctx: &CtxMap, tile| ctx.get::<World>().unwrap().mining_target(tile);
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "sand");
    assert!(target(&*ctx.read().await, 3 << 16)["resource"].is_null());
    let mut overlay = pos.to_be_bytes().to_vec();
    overlay.extend(3u16.to_be_bytes()); // Lead
    process(&ctx, frame(Opcode::SET_OVERLAY, &overlay)).await?;
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "lead");
    let mut floors = 1u16.to_be_bytes().to_vec(); // Stone
    floors.extend(1u16.to_be_bytes());
    floors.extend(pos.to_be_bytes());
    process(&ctx, frame(Opcode::SET_TILE_FLOORS, &floors)).await?;
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "lead");
    let mut rect = vec![];
    for v in [1i32, 0, 2, 1] {
        rect.extend(v.to_be_bytes());
    }
    rect.extend(6u16.to_be_bytes()); // Crystal thorium ore
    process(&ctx, frame(Opcode::FILL_TILE_OVERLAYS, &rect)).await?;
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "thorium");
    assert_eq!(target(&*ctx.read().await, 0)["resource"], "copper");
    process(&ctx, building(pos, 5)).await?;
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "graphite");
    process(&ctx, frame(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    assert!(target(&*ctx.read().await, pos)["resource"].is_null());
    process(&ctx, mining_world()).await?;
    assert_eq!(target(&*ctx.read().await, pos)["resource"], "sand");
    Ok(())
}

#[test]
fn mindustry_saved_entities_skip_unrecognized_revisions_before_a_named_unit() -> anyhow::Result<()>
{
    use super::fields::Fields;
    use super::world::{World, read_entities};
    let mut world = World::default();
    world
        .content
        .insert(6, vec!["dagger".into(), "mono".into()]);
    let mut data = 2u32.to_be_bytes().to_vec();
    // Both records have their own length, unlike the UDP sync stream.
    let mut legacy = vec![10]; // Fire
    legacy.extend(5u32.to_be_bytes());
    legacy.extend(0u16.to_be_bytes()); // Unsupported revision
    legacy.extend([0xaa, 0xbb]);
    data.extend((legacy.len() as u32).to_be_bytes());
    data.extend(legacy);
    let mut unit = vec![3]; // UnitEntity
    unit.extend(91u32.to_be_bytes());
    unit.extend(unit_data(true, None));
    data.extend((unit.len() as u32).to_be_bytes());
    let start = data.len();
    data.extend(unit);
    let mut fields = Fields::new(&data);
    let rows = read_entities(&mut fields, &mut world)?;
    assert_eq!(fields.remaining(), 0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "mono");
    assert_eq!(world.objects[&91]["health"], 90.);
    assert!(!world.objects.contains_key(&5));
    assert_eq!(fields.offsets["entities/0/object_id"].offset, start + 1);
    assert_eq!(fields.offsets["entities/0/x"].offset, data.len() - 8);
    // Truncation inside a known chunk must still be rejected.
    data.pop();
    assert!(read_entities(&mut Fields::new(&data), &mut World::default()).is_err());
    Ok(())
}

#[tokio::test]
async fn mindustry_payload_unit_preserves_the_next_player_and_its_offsets() -> anyhow::Result<()> {
    use super::world::World;
    let ctx = context().await?;
    ctx.write()
        .await
        .get_mut::<World>()
        .unwrap()
        .content
        .insert(6, vec!["dagger".into(), "mono".into()]);
    let mut unit = 91u32.to_be_bytes().to_vec();
    unit.push(5); // PayloadUnit
    unit.extend(unit_data(false, Some(unit_data(true, None))));
    let next = 4 + unit.len();
    let packet = process(&ctx, entities(&[unit, player(18, Some("Nova"), 88.)])).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(data["entities"][0]["payloads"][0]["name"], "mono");
    assert_eq!(data["entities"][0]["payloads"][0]["health"], 90.);
    assert_eq!(data["entities"][1]["name"], "Nova");
    assert_eq!(
        packet.field_bits("entities/1/object_id"),
        Some(next * 8..(next + 4) * 8)
    );
    let source = Processors.object_source().unwrap();
    assert_eq!((source.list)(&*ctx.read().await).len(), 2);
    // Fog of war hides just this unit and must retain the player's state.
    let mut hidden = 1u32.to_be_bytes().to_vec();
    hidden.extend(91u32.to_be_bytes());
    let packet = process(&ctx, frame(Opcode::HIDDEN_SNAPSHOT, &hidden)).await?;
    let event = Processors.activity_source().unwrap()(&packet)
        .events
        .remove(0);
    assert_eq!(event.objects, [91]);
    assert_eq!(packet.field_bits(&event.path), Some(32..64));
    assert_eq!((source.list)(&*ctx.read().await)[0].name, "Nova");
    Ok(())
}

#[tokio::test]
async fn mindustry_retired_sync_ids_consume_late_rows_without_respawning() -> anyhow::Result<()> {
    let source = Processors.object_source().unwrap();
    let collect = Processors.activity_source().unwrap();
    let ctx = context().await?;
    process(&ctx, mining_world()).await?;
    let mut unit = 91u32.to_be_bytes().to_vec();
    unit.push(3); // UnitEntity
    unit.extend(unit_data(false, None));
    let departed = player(7, Some("Nova"), 24.0);
    let next = player(18, Some("Iris"), 88.0);
    process(&ctx, entities(&[departed.clone(), unit.clone()])).await?;
    process(&ctx, frame(Opcode::UNIT_DEATH, &91u32.to_be_bytes())).await?;
    process(&ctx, frame(Opcode::PLAYER_DISCONNECT, &7u32.to_be_bytes())).await?;

    // UDP can deliver the old rows after both reliable removals. Each still
    // consumes its fields, so the third record starts at its original offset.
    let start = 4 + unit.len() + departed.len();
    let late = process(&ctx, entities(&[unit.clone(), departed, next])).await?;
    let data: Value = serde_json::from_str(&late.content.json)?;
    assert_eq!(data["entities"][0]["stale"], true);
    assert_eq!(data["entities"][1]["stale"], true);
    assert_eq!(data["entities"][2]["name"], "Iris");
    assert_eq!(
        late.field_bits("entities/2/object_id"),
        Some(start * 8..(start + 4) * 8)
    );
    let events = collect(&late).events;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].objects, [18]);
    assert!((source.inspect)(&*ctx.read().await, 7).is_none());
    let spawn = process(&ctx, frame(Opcode::UNIT_SPAWN, &unit)).await?;
    assert!(collect(&spawn).events.is_empty());
    assert!((source.inspect)(&*ctx.read().await, 91).is_none());

    // A reliable destroy can even arrive before this unit was first seen.
    process(&ctx, frame(Opcode::UNIT_DESTROY, &92u32.to_be_bytes())).await?;
    let mut unseen = unit.clone();
    unseen[..4].copy_from_slice(&92u32.to_be_bytes());
    process(&ctx, entities(&[unseen])).await?;
    assert!((source.inspect)(&*ctx.read().await, 92).is_none());

    // A new map can use the same IDs. Fog of war also permits a later reveal.
    process(&ctx, frame(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    process(&ctx, mining_world()).await?;
    process(&ctx, frame(Opcode::UNIT_SPAWN, &unit)).await?;
    assert!((source.inspect)(&*ctx.read().await, 91).is_some());
    let mut hidden = 1u32.to_be_bytes().to_vec();
    hidden.extend(91u32.to_be_bytes());
    process(&ctx, frame(Opcode::HIDDEN_SNAPSHOT, &hidden)).await?;
    assert!((source.inspect)(&*ctx.read().await, 91).is_none());
    process(&ctx, entities(&[unit])).await?;
    assert!((source.inspect)(&*ctx.read().await, 91).is_some());
    Ok(())
}

#[tokio::test]
async fn mindustry_payload_pickups_distinguish_carrier_cargo_and_source() -> anyhow::Result<()> {
    use super::{fixtures, objects::building_id, world::World};
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    for wire in fixtures::transport_tiles() {
        process(&ctx, wire).await?;
    }
    let stocks = || fixtures::logistics(&[1], None);
    let snapshot = process(&ctx, stocks()).await?;
    let data: Value = serde_json::from_str(&snapshot.content.json)?;
    let stack = data["buildings"][0]["item_stack_ids"][0].as_u64().unwrap();
    let carrier = [2, 0, 0, 0, 7]; // TypeIO unit reference
    let mut pickup = carrier.to_vec();
    pickup.extend(0u32.to_be_bytes()); // Conveyor at (0, 0)
    pickup.push(0); // Take stored cargo only
    process(&ctx, frame(Opcode::PICKED_BUILD_PAYLOAD, &pickup)).await?;
    assert!((source.inspect)(&*ctx.read().await, stack).is_some());

    *pickup.last_mut().unwrap() = 1; // Lift the building itself
    let packet = process(&ctx, frame(Opcode::PICKED_BUILD_PAYLOAD, &pickup)).await?;
    let events = Processors.activity_source().unwrap()(&packet).events;
    assert_eq!(events[0].path, "tile");
    assert_eq!(packet.field_bits(&events[0].path), Some(40..72));
    for id in [7, building_id(0), stack] {
        assert!(events[0].objects.contains(&id));
    }
    process(&ctx, stocks()).await?; // Last reply from the old conveyor
    {
        let guard = ctx.read().await;
        let world = guard.get::<World>().unwrap();
        assert_eq!(world.terrain.block(0), Some(0));
        assert!(!world.logistics.contains(&building_id(0)));
        assert!((source.inspect)(&guard, building_id(0)).is_none());
        assert!((source.inspect)(&guard, stack).is_none());
    }

    // Picking up a unit removes the target, never the carrier. Cargo can reappear.
    let unit = |id: u32| {
        let mut row = id.to_be_bytes().to_vec();
        row.push(3);
        row.extend(unit_data(false, None));
        row
    };
    process(&ctx, entities(&[unit(7), unit(8)])).await?;
    // A missing building reference must not remove the carrier as a fallback.
    pickup[5..9].copy_from_slice(&u32::MAX.to_be_bytes());
    process(&ctx, frame(Opcode::PICKED_BUILD_PAYLOAD, &pickup)).await?;
    assert!((source.inspect)(&*ctx.read().await, 7).is_some());
    let mut take = carrier.to_vec();
    take.extend([2, 0, 0, 0, 8]);
    let packet = process(&ctx, frame(Opcode::PICKED_UNIT_PAYLOAD, &take)).await?;
    assert_eq!(
        Processors.activity_source().unwrap()(&packet).events[0].path,
        "target/id"
    );
    assert!((source.inspect)(&*ctx.read().await, 7).is_some());
    assert!((source.inspect)(&*ctx.read().await, 8).is_none());
    process(&ctx, entities(&[unit(8)])).await?;
    assert!((source.inspect)(&*ctx.read().await, 8).is_some());
    Ok(())
}

#[tokio::test]
async fn mindustry_payload_drop_uses_last_building_and_reconciles_snapshots() -> anyhow::Result<()>
{
    use super::{
        fixtures::{building_payload, carrier, drop_payload},
        objects::building_id,
        world::World,
    };
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    ctx.write()
        .await
        .get_mut::<World>()
        .unwrap()
        .content
        .get_mut(&1)
        .unwrap()
        .push("container".into()); // Local content ID 12
    // The top payload is a router. A second payload (a container) remains on board.
    let cargo = || vec![building_payload(12), building_payload(10)];
    process(&ctx, carrier(71, cargo())).await?;
    let tile = 2 << 16 | 1;
    let id = building_id(tile);
    let packet = process(&ctx, drop_payload(71, 15.75, 8.25)).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    {
        let guard = ctx.read().await;
        let world = guard.get::<World>().unwrap();
        assert_eq!(world.terrain.block(tile), Some(10));
        assert!(world.logistics.contains(&id));
        let router = (source.inspect)(&guard, id).unwrap();
        assert_eq!(router["name"], "router");
        assert_eq!(router["rotation"], 3);
        assert_eq!(router["team"], 1);
        assert_eq!(router["items"][0]["amount"], 4);
        assert_eq!((source.inspect)(&guard, 71).unwrap()["payload_count"], 1);
        assert!(source.mentions(&data, id));
        assert_eq!(data["x"], 15.75); // Wire coordinates remain separate from the tile.
        let stack = (source.list)(&guard)
            .into_iter()
            .find(|r| r.kind == "ItemStack")
            .unwrap();
        let event = &Processors.activity_source().unwrap()(&packet).events[0];
        assert!(event.objects.contains(&stack.id));
        assert!(event.objects.contains(&71));
        assert!(packet.field_bits(&event.path).is_some());
    }

    // One stale UDP update cannot undo the drop. A second observation
    // of the same cargo contradicts the prediction.
    process(&ctx, carrier(71, cargo())).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_some());
    process(&ctx, carrier(71, cargo())).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    assert_eq!(
        ctx.read().await.get::<World>().unwrap().terrain.block(tile),
        Some(0)
    );
    process(&ctx, drop_payload(71, 16., 8.)).await?;
    process(&ctx, carrier(71, vec![building_payload(12)])).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_some());

    // Even-sized blocks use a half-tile offset. Reject footprints crossing the edge.
    process(&ctx, drop_payload(71, 12., 12.)).await?;
    assert!((source.inspect)(&*ctx.read().await, building_id(1 << 16 | 1)).is_none());
    process(&ctx, drop_payload(71, 4., 4.)).await?;
    let guard = ctx.read().await;
    assert_eq!(
        (source.inspect)(&guard, building_id(0)).unwrap()["name"],
        "container"
    );
    assert_eq!((source.inspect)(&guard, 71).unwrap()["payload_count"], 0);
    for cell in [0, 1, 1 << 16, 1 << 16 | 1] {
        assert_eq!(guard.get::<World>().unwrap().terrain.block(cell), Some(12));
    }
    Ok(())
}

#[tokio::test]
async fn mindustry_block_snapshot_confirms_dropped_inventory() -> anyhow::Result<()> {
    use super::{
        fixtures::{building_payload, carrier, drop_payload},
        objects::building_id,
    };
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    let router = building_payload(10);
    let loaded = || carrier(71, vec![router.clone()]);
    process(&ctx, loaded()).await?;
    for x in [f32::NAN, f32::INFINITY, -20.0] {
        process(&ctx, drop_payload(71, x, 0.)).await?;
    }
    assert_eq!(
        (source.inspect)(&*ctx.read().await, 71).unwrap()["payload_count"],
        1
    );
    process(&ctx, drop_payload(71, 0., 0.)).await?;

    // A block reply has tile and block IDs, then the building body without
    // the payload's presence, tag, block and revision fields.
    let mut record = 0u32.to_be_bytes().to_vec();
    record.extend(10u16.to_be_bytes());
    record.extend(&router[5..]);
    let mut body = 1u16.to_be_bytes().to_vec();
    body.extend((record.len() as u16).to_be_bytes());
    body.extend(record);
    let packet = process(&ctx, frame(Opcode::BLOCK_SNAPSHOT, &body)).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    assert!(data["buildings"][0]["stale"].is_null());
    for _ in 0..2 {
        process(&ctx, loaded()).await?;
    }
    let confirmed = (source.inspect)(&*ctx.read().await, building_id(0)).unwrap();
    assert!(confirmed.get("pending_carrier_id").is_none());
    assert_eq!(confirmed["items_source"], "BLOCK_SNAPSHOT");
    Ok(())
}

#[tokio::test]
async fn mindustry_payload_drop_moves_a_picked_conveyor_between_snapshots() -> anyhow::Result<()> {
    use super::{
        fixtures::{carrier, drop_payload, logistics, transport_tiles},
        objects::building_id,
        world::World,
    };
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    for wire in transport_tiles() {
        process(&ctx, wire).await?;
    }
    process(&ctx, logistics(&[0, 1], None)).await?;
    process(&ctx, carrier(71, vec![])).await?;
    let pickup = [2, 0, 0, 0, 71, 0, 0, 0, 0, 1]; // Carrier, tile (0,0), ground
    process(&ctx, frame(Opcode::PICKED_BUILD_PAYLOAD, &pickup)).await?;
    // The first drop is over another building. It must not overwrite the conduit.
    process(&ctx, drop_payload(71, 8., 0.)).await?;
    assert_eq!(
        (source.inspect)(&*ctx.read().await, building_id(1 << 16)).unwrap()["name"],
        "conduit"
    );
    process(&ctx, drop_payload(71, 8., 8.)).await?;
    process(&ctx, drop_payload(71, 16., 8.)).await?; // Nothing left to drop
    let guard = ctx.read().await;
    let world = guard.get::<World>().unwrap();
    let dest = building_id(1 << 16 | 1);
    assert!(!world.logistics.contains(&building_id(0)));
    assert!(world.logistics.contains(&dest));
    let belt = (source.inspect)(&guard, dest).unwrap();
    assert_eq!(belt["belt"][1]["name"], "lead");
    assert_eq!(belt["tile_x"], 1);
    assert_eq!(belt["tile_y"], 1);
    assert!((source.inspect)(&guard, building_id(2 << 16 | 1)).is_none());
    Ok(())
}

#[tokio::test]
async fn mindustry_core_resources_follow_content_and_wave_changes() -> anyhow::Result<()> {
    use super::world::World;
    let ctx = context().await?;
    ctx.write()
        .await
        .get_mut::<World>()
        .unwrap()
        .content
        .insert(0, vec!["copper".into()]);
    let mut bytes = 90f32.to_be_bytes().to_vec();
    bytes.extend(3i32.to_be_bytes()); // Wave
    bytes.extend(12i32.to_be_bytes()); // Enemies
    bytes.extend([0, 0]); // Running, game not over
    bytes.extend(5i32.to_be_bytes()); // Universe seconds
    bytes.push(60); // TPS
    bytes.extend([0; 16]); // Random state
    bytes.extend(10u16.to_be_bytes()); // Core data length
    bytes.extend([1, 1]); // One team, Sharded
    bytes.extend(1u16.to_be_bytes());
    bytes.extend(0u16.to_be_bytes());
    bytes.extend(100i32.to_be_bytes());
    let packet = process(&ctx, frame(Opcode::STATE_SNAPSHOT, &bytes)).await?;
    let source = Processors.object_source().unwrap();
    let team = (source.inspect)(&*ctx.read().await, super::objects::team_id(1)).unwrap();
    assert_eq!(team["items"][0]["name"], "copper");
    assert_eq!(team["items"][0]["amount"], 100);
    let collect = Processors.activity_source().unwrap();
    let events = collect(&packet).events;
    assert_eq!(events[0].kind, "WAVE");
    assert_eq!(events[1].object_types.as_ref(), ["Team"]);
    let duplicate = process(&ctx, frame(Opcode::STATE_SNAPSHOT, &bytes)).await?;
    assert!(collect(&duplicate).events.is_empty());
    let end = bytes.len();
    bytes[end - 4..].copy_from_slice(&110i32.to_be_bytes());
    let changed = process(&ctx, frame(Opcode::STATE_SNAPSHOT, &bytes)).await?;
    let event = collect(&changed).events.remove(0);
    assert_eq!(event.path, "cores/0/items/0/amount");
    assert_eq!(
        changed.field_bits(&event.path),
        Some((end - 4) * 8..end * 8)
    );
    Ok(())
}

#[tokio::test]
async fn mindustry_core_cards_share_team_counts_without_double_counting_transfers()
-> anyhow::Result<()> {
    use super::{fixtures::stockpile, objects::building_id};
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    for tile in [0, 1] {
        process(&ctx, building(tile, 7)).await?;
    }
    process(&ctx, stockpile(&[(0, 200)])).await?;
    let packet = process(&ctx, stockpile(&[(0, 338), (1, 280)])).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let collect = Processors.activity_source().unwrap();
    let event = collect(&packet).events.remove(0);
    for tile in [0, 1] {
        let id = building_id(tile);
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        assert_eq!(card["items_source"], "STATE_SNAPSHOT");
        assert_eq!(card["items"][0]["amount"], 338);
        assert_eq!(card["items"][1]["name"], "lead");
        assert_eq!(card["items"][1]["amount"], 280);
        assert!(source.mentions(&data, id) && event.objects.contains(&id));
    }
    let mut transfer = vec![2]; // Unit tag
    transfer.extend(679u32.to_be_bytes());
    transfer.extend(1i16.to_be_bytes()); // Lead
    transfer.extend(1i32.to_be_bytes());
    transfer.extend([0; 8]); // X, Y
    transfer.extend(0u32.to_be_bytes()); // Core at (0, 0)
    let moved = process(&ctx, frame(Opcode::TRANSFER_ITEM_TO, &transfer)).await?;
    let moved: Value = serde_json::from_str(&moved.content.json)?;
    let id = source.selected_id(&moved, "item_stack_ids/0").unwrap();
    assert!(event.objects.contains(&id));
    assert_eq!(
        (source.inspect)(&*ctx.read().await, id).unwrap()["amount"],
        280
    );
    // A replacement on the same tile must stop receiving shared balances.
    process(&ctx, building(0, 10)).await?;
    process(&ctx, stockpile(&[(1, 290)])).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    assert!((source.inspect)(&*ctx.read().await, building_id(0)).unwrap()["items"].is_null());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, building_id(1)).unwrap()["items"][0]["amount"],
        290
    );
    Ok(())
}

#[tokio::test]
async fn mindustry_logistics_stacks_follow_tiles_liquids_and_removals() -> anyhow::Result<()> {
    use super::{fixtures::logistics, objects::building_id};
    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    let collect = Processors.activity_source().unwrap();
    process(&ctx, mining_world()).await?;
    for wire in super::fixtures::transport_tiles() {
        process(&ctx, wire).await?;
    }
    let packet = process(&ctx, logistics(&[0, 1, 0], Some((0, 7.25)))).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let rows = (source.list)(&*ctx.read().await);
    assert_eq!(rows.iter().filter(|row| row.kind == "ItemStack").count(), 5);
    assert_eq!(
        rows.iter().filter(|row| row.kind == "LiquidStack").count(),
        1
    );
    let list_name = |tile| {
        &rows
            .iter()
            .find(|row| row.id == building_id(tile))
            .unwrap()
            .name
    };
    assert!(list_name(0).contains("copper ×2, lead ×1"));
    assert!(list_name(1 << 16).contains("water 7.25"));
    assert!(list_name(2 << 16).contains("lead ×1"));
    assert!(list_name(1).contains("copper ×40, lead ×80"));
    let belt = (source.inspect)(&*ctx.read().await, building_id(0)).unwrap();
    assert_eq!(belt["belt"][1]["name"], "lead");
    let water = source
        .selected_id(&data, "buildings/1/liquid_stack_ids/0")
        .unwrap();
    let copper = source
        .selected_id(&data, "buildings/0/item_stack_ids/0")
        .unwrap();
    let lead = source
        .selected_id(&data, "buildings/0/item_stack_ids/1")
        .unwrap();
    assert_ne!(water, copper);
    assert_eq!(
        (source.inspect)(&*ctx.read().await, copper).unwrap()["amount"],
        2
    );
    let next = process(&ctx, logistics(&[1, 0], Some((0, 2.5)))).await?;
    let event = collect(&next)
        .events
        .into_iter()
        .find(|e| e.objects.contains(&water))
        .unwrap();
    assert_eq!(event.path, "buildings/1/liquids/0/amount");
    let range = next.field_bits(&event.path).unwrap();
    assert_eq!(
        next.content.body[range.start / 8..range.end / 8],
        2.5f32.to_be_bytes()
    );
    assert_eq!(
        (source.inspect)(&*ctx.read().await, water).unwrap()["amount"],
        2.5
    );
    assert_eq!(
        (source.inspect)(&*ctx.read().await, lead).unwrap()["amount"],
        1
    );
    let empty = process(&ctx, logistics(&[], None)).await?;
    let data: Value = serde_json::from_str(&empty.content.json)?;
    for id in [water, copper, lead] {
        assert!((source.inspect)(&*ctx.read().await, id).is_none());
        assert!(source.mentions(&data, id));
        assert!(
            collect(&empty)
                .events
                .iter()
                .any(|e| e.objects.contains(&id))
        );
    }
    let events = collect(&empty).events;
    assert_eq!(events[0].path, "buildings/0/items_count");
    assert_eq!(events[1].path, "buildings/1/liquids_count");
    let again = process(&ctx, logistics(&[], None)).await?;
    assert!(collect(&again).events.is_empty());
    process(&ctx, logistics(&[0], Some((0, 4.5)))).await?;
    assert_eq!(
        (source.inspect)(&*ctx.read().await, copper).unwrap()["amount"],
        1
    );
    assert_eq!(
        (source.inspect)(&*ctx.read().await, water).unwrap()["amount"],
        4.5
    );
    process(&ctx, building(0, 0)).await?;
    process(&ctx, building(1 << 16, 10)).await?; // Replace pipe with a router
    let late = process(&ctx, logistics(&[0], Some((0, 4.5)))).await?;
    let data: Value = serde_json::from_str(&late.content.json)?;
    assert_eq!(data["buildings"][0]["stale"], true);
    assert!((source.inspect)(&*ctx.read().await, copper).is_none());
    assert!((source.inspect)(&*ctx.read().await, water).is_none());
    assert_eq!(
        (source.inspect)(&*ctx.read().await, building_id(1 << 16)).unwrap()["name"],
        "router"
    );
    process(&ctx, frame(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn mindustry_fill_tile_blocks_replaces_buildings_and_retires_stacks() -> anyhow::Result<()> {
    use super::{fixtures, objects::building_id, world::World};

    fn fill(corners: [i32; 4], block: u16, team: u8) -> Vec<u8> {
        let mut body = Vec::new();
        for coordinate in corners {
            body.extend(coordinate.to_be_bytes());
        }
        body.extend(block.to_be_bytes());
        body.push(team);
        frame(Opcode::FILL_TILE_BLOCKS, &body)
    }

    let ctx = context().await?;
    let source = Processors.object_source().unwrap();
    process(&ctx, mining_world()).await?;
    for wire in fixtures::transport_tiles() {
        process(&ctx, wire).await?;
    }
    let stocks = || fixtures::logistics(&[1], Some((0, 3.5)));
    let packet = process(&ctx, stocks()).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let lead = data["buildings"][0]["item_stack_ids"][0].as_u64().unwrap();
    let water = data["buildings"][1]["liquid_stack_ids"][0]
        .as_u64()
        .unwrap();

    // Clear just the belt and pipe. The router to the right and vault below survive.
    let clear = process(&ctx, fill([0, 0, 1, 0], 0, 1)).await?;
    let data: Value = serde_json::from_str(&clear.content.json)?;
    {
        let guard = ctx.read().await;
        let world = guard.get::<World>().unwrap();
        for id in [building_id(0), building_id(1 << 16), lead, water] {
            assert!((source.inspect)(&guard, id).is_none());
            assert!(!world.logistics.contains(&id));
            assert!(source.mentions(&data, id));
        }
        assert_eq!(world.logistics.len(), 2);
        assert!(world.logistics.contains(&building_id(2 << 16)));
        assert!(world.logistics.contains(&building_id(1)));
    }
    assert_eq!(clear.field_bits("block"), Some(128..144));
    let events = Processors.activity_source().unwrap()(&clear).events;
    assert!(
        events
            .iter()
            .any(|e| e.objects.contains(&lead) && e.path == "block")
    );
    process(&ctx, stocks()).await?; // A late UDP reply must not resurrect the belt.
    assert!((source.inspect)(&*ctx.read().await, lead).is_none());

    // Replace the vault and build on empty tiles. Old cargo and team must not carry over.
    process(&ctx, fill([0, 0, 1, 1], 7, 2)).await?;
    {
        let guard = ctx.read().await;
        let world = guard.get::<World>().unwrap();
        assert_eq!(world.cores.len(), 4);
        assert_eq!(world.logistics.len(), 1);
        let core = (source.inspect)(&guard, building_id(1)).unwrap();
        assert_eq!(core["name"], "core-shard");
        assert_eq!(core["team"], 2);
        assert!(core.get("items").is_none());
    }

    // Tile.fillTileBlocks returns at (0, 2), before visiting the next column.
    process(&ctx, fill([0, 0, 2, 2], 8, 1)).await?;
    // Invalid starts and reversed corners are no-ops, even with a huge upper bound.
    for corners in [[-1, 0, i32::MAX, 1], [1, 0, 0, 1], [0, 1, 2, 0]] {
        process(&ctx, fill(corners, 0, 1)).await?;
    }
    let guard = ctx.read().await;
    let world = guard.get::<World>().unwrap();
    assert_eq!(world.cores.len(), 2);
    assert_eq!(world.logistics.len(), 3);
    assert_eq!(world.terrain.block(1), Some(8));
    assert_eq!(world.terrain.block(1 << 16), Some(7));
    assert_eq!(world.terrain.block(2 << 16), Some(10));
    Ok(())
}

#[tokio::test]
async fn mindustry_transport_queues_ignore_vacant_slots_and_keep_item_offsets() -> anyhow::Result<()>
{
    use super::{objects::building_id, world::World};
    let ctx = context().await?;
    process(&ctx, mining_world()).await?;
    ctx.write()
        .await
        .get_mut::<World>()
        .unwrap()
        .content
        .get_mut(&1)
        .unwrap()
        .extend(["junction".into(), "bridge-conveyor".into()]);
    process(&ctx, building(0, 12)).await?;
    process(&ctx, building(1, 13)).await?;
    let mut body = vec![];
    for (tile, block) in [(0u32, 12u16), (1, 13)] {
        body.extend(tile.to_be_bytes());
        body.extend(block.to_be_bytes());
        body.extend(40f32.to_be_bytes()); // Health
        body.extend([0x80, 1, 3, 1]); // Rotation, team, version, enabled
        if block == 12 {
            body.extend([8, 255, 255]); // Junction has no ItemModule
            for lane in 0..4 {
                body.extend([u8::from(lane == 2), 1]); // One slot per lane, only one occupied
                body.extend(0u16.to_be_bytes());
                body.extend(100f32.to_be_bytes()); // Entry tick
                body.extend(1u16.to_be_bytes()); // Even the unused lanes retain old IDs
            }
        } else {
            body.push(9); // Bridge input module, one copper awaiting transport
            body.extend(1u16.to_be_bytes());
            body.extend(0u16.to_be_bytes());
            body.extend(1i32.to_be_bytes());
            body.extend([255, 255]); // Efficiencies
            body.extend((-1i32).to_be_bytes()); // No link
            body.extend(0f32.to_be_bytes()); // Warmup
            body.extend([0, 0]); // No incoming bridges, idle
            body.extend([1, 2]); // One occupied slot and one vacant
            body.extend(100f32.to_be_bytes());
            body.extend(1u16.to_be_bytes()); // One lead in transit
            body.extend((-1i16).to_be_bytes());
            body.extend([0; 8]);
        }
    }
    let mut data = 2u16.to_be_bytes().to_vec();
    data.extend((body.len() as u16).to_be_bytes());
    data.extend(body);
    let p = process(&ctx, frame(Opcode::BLOCK_SNAPSHOT, &data)).await?;
    for path in [
        "buildings/0/buffers/2/entries/0/item",
        "buildings/1/buffers/0/entries/0/item",
    ] {
        let bits = p.field_bits(path).unwrap();
        assert_eq!(
            p.content.body[bits.start / 8..bits.end / 8],
            1u16.to_be_bytes()
        );
    }
    let source = Processors.object_source().unwrap();
    let junction = (source.inspect)(&*ctx.read().await, building_id(0)).unwrap();
    assert_eq!(junction["items"][0]["amount"], 1);
    assert_eq!(junction["items"][0]["name"], "lead");
    let bridge = (source.inspect)(&*ctx.read().await, building_id(1)).unwrap();
    assert_eq!(bridge["items"][0]["name"], "copper");
    assert_eq!(bridge["items"][1]["name"], "lead");
    Ok(())
}

#[tokio::test]
async fn mindustry_two_block_snapshots_advance_over_the_first_inventory_and_tail()
-> anyhow::Result<()> {
    use super::world::World;
    let ctx = context().await?;
    ctx.write()
        .await
        .get_mut::<World>()
        .unwrap()
        .content
        .insert(1, vec!["air".into(), "item-source".into(), "vault".into()]);
    let mut records = vec![];
    for (tile, block) in [(7u32, 1u16), (11, 2)] {
        records.extend(tile.to_be_bytes());
        records.extend(block.to_be_bytes());
        records.extend(400f32.to_be_bytes());
        records.extend([0x80, 1, 3, 1, 9]); // Rotation, team, base revision, enabled, items
        records.extend(1u16.to_be_bytes()); // One stack
        records.extend(3u16.to_be_bytes());
        records.extend(55i32.to_be_bytes());
        records.extend([255, 0]); // Efficiency and optional efficiency
        if block == 1 {
            records.extend(2i16.to_be_bytes());
        } // Selected source output
    }
    let mut data = 2u16.to_be_bytes().to_vec();
    data.extend((records.len() as u16).to_be_bytes());
    data.extend(records);
    let packet = process(&ctx, frame(Opcode::BLOCK_SNAPSHOT, &data)).await?;
    let value: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(value["buildings"][0]["selection"], 2);
    assert_eq!(value["buildings"][1]["name"], "vault");
    let range = packet.field_bits("buildings/1/items/0/amount").unwrap();
    assert_eq!(
        packet.content.body[range.start / 8..range.end / 8],
        55i32.to_be_bytes()
    );
    Ok(())
}
