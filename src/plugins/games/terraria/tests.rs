use super::fixtures::*;
use super::opcodes::Module;
use super::*;
use binrw::{BinRead, BinWrite};
use fields::Text;
use serde_json::Value;
use std::io::Cursor;

#[test]
fn terraria_frame_boundaries_and_unknown_messages() -> anyhow::Result<()> {
    let ctx = CtxMap::default();
    let mut reader = PacketReader;
    // A life update and an unknown, empty message in the same TCP segment.
    let mut bytes = vec![8, 0, Opcode::PLAYER_LIFE, 3, 80, 0, 100, 0, 3, 0, 222];
    for n in 0..8 {
        let err = reader.read(&mut bytes[..n], &ctx).unwrap_err();
        assert!(reader.is_incomplete(&err));
    }
    let packet = reader.read(&mut bytes, &ctx)?;
    assert_eq!(packet.metadata.packet_size, 8);
    assert_eq!(packet.content.body, [3, 80, 0, 100, 0]);
    assert_eq!(PacketSerializer.serialize(&packet, &ctx)?, bytes[..8]);
    let unknown = reader.read(&mut bytes[8..], &ctx)?;
    assert_eq!(unknown.metadata.packet_name, "UNKNOWN_222");
    assert!(unknown.content.body.is_empty());
    let err = reader.read(&mut [2, 0], &ctx).unwrap_err();
    assert!(!reader.is_incomplete(&err));
    Ok(())
}

#[test]
fn terraria_text_uses_utf8_byte_count() -> anyhow::Result<()> {
    let name = Text("я".repeat(65));
    let mut cursor = Cursor::new(Vec::new());
    name.write_le(&mut cursor)?;
    assert_eq!(cursor.get_ref()[..2], [0x82, 1]);
    assert_eq!(name.calculate(&mut MetadataContext::default()).offset, 132);
    cursor.set_position(0);
    assert_eq!(Text::read_le(&mut cursor)?.0, name.0);
    for bytes in [
        &[0x80, 0x00][..],
        &[0xff, 0xff, 0xff, 0xff, 0x10],
        &[1, 0xff],
    ] {
        assert!(Text::read_le(&mut Cursor::new(bytes)).is_err());
    }
    Ok(())
}

#[test]
fn terraria_each_incoming_message_has_one_owner() -> anyhow::Result<()> {
    use Opcode as Op;
    let mut processors = Processors.get_processors();
    let ctx = CtxMap::default();
    let mut handlers = |id: &PacketOpcode| -> anyhow::Result<usize> {
        let mut count = 0;
        for processor in processors.iter_mut() {
            count += processor.get_handlers(id, &ctx)?.len();
        }
        Ok(count)
    };
    for id in 1..=Op::CUSTOM_SERVER_ACK {
        let name = Op::get_opcode_name(id).unwrap();
        let code = PacketOpcode::U8(id);
        // Client credentials, outgoing requests, unused IDs and the NetManager
        // envelope are never dispatched as inbound packets on a PC connection.
        let inbound = !matches!(
            id,
            Op::HELLO
                | Op::REQUEST_WORLD_DATA
                | Op::SPAWN_TILE_DATA
                | Op::SEND_PASSWORD
                | Op::CLIENT_UUID
                | Op::SOCIAL_HANDSHAKE
                | Op::HOST_TOKEN
                | Op::NET_MODULES
                | Op::CLIENT_SYNCED_INVENTORY
                | Op::RESERVED_15
                | Op::UNUSED_MELEE_STRIKE
                | Op::UNUSED_25
                | Op::UNUSED_26
                | Op::RESERVED_44
                | Op::RESERVED_67
                | Op::UNUSED_83
                | Op::SYNC_ITEMS_WITH_SHIMMER_DEPRECATED
                | Op::SYNC_ITEM_CANNOT_BE_TAKEN_BY_ENEMIES_DEPRECATED
        );
        assert_eq!(handlers(&code)?, usize::from(inbound), "{name}");
        let gameplay = inbound
            && !matches!(
                id,
                Op::KICK
                    | Op::PLAYER_INFO
                    | Op::STATUS_TEXT_SIZE
                    | Op::SET_TIME
                    | Op::REQUEST_PASSWORD
                    | Op::INITIAL_SPAWN
                    | Op::DEV_COMMANDS
                    | Op::FINISHED_CONNECTING_TO_SERVER
                    | Op::SET_COUNTS_AS_HOST_FOR_GAMEPLAY
                    | Op::PING
                    | Op::DAMAGE_NPC_ACK
                    | Op::SERVER_INFO
                    | Op::PLAYER_PLATFORM_INFO
                    | Op::CUSTOM_SERVER_ACK
            );
        assert_eq!(activity::action(&code).is_some(), gameplay, "{name}");
    }
    for id in Module::NET_LIQUID..=Module::NET_WALL_SCAN {
        let code = PacketOpcode::U32(id);
        assert_eq!(handlers(&code)?, 1, "{:?}", Module::get_opcode_name(id));
        assert!(activity::action(&code).is_some());
    }
    assert_eq!(handlers(&PacketOpcode::U8(255))?, 0);
    assert_eq!(handlers(&PacketOpcode::U32(0x52_ffff))?, 0);
    Ok(())
}

async fn process(ctx: &SharedContext, mut wire: Vec<u8>) -> anyhow::Result<Packet> {
    let mut packet = PacketReader.read(&mut wire, &*ctx.read().await)?;
    for mut processor in Processors.get_processors() {
        let outputs = processor
            .process(&mut packet, ctx.clone())
            .await?
            .unwrap_or_default();
        assert!(
            outputs.is_empty(),
            "offline processing must not send {}",
            packet.metadata.packet_name
        );
    }
    Ok(packet)
}

fn row(packet: &Packet) -> Value {
    serde_json::from_str(&packet.content.json).unwrap()
}

#[tokio::test]
async fn terraria_net_modules_share_the_frame_but_not_the_header() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let mut liquid = vec![0, 0]; // NetLiquidModule
    liquid.extend(2u16.to_le_bytes());
    for (x, y, amount, kind) in [(7i16, 9i16, 64, 0), (8, 11, 205, 3)] {
        liquid.extend(y.to_le_bytes());
        liquid.extend(x.to_le_bytes());
        liquid.extend([amount, kind]);
    }
    let wire = frame(Opcode::NET_MODULES, &liquid);
    let packet = process(&ctx, wire.clone()).await?;
    assert!(matches!(
        packet.metadata.opcode,
        PacketOpcode::U32(Module::NET_LIQUID)
    ));
    assert_eq!(packet.content.body, liquid[2..]);
    assert_eq!(PacketSerializer.serialize(&packet, &CtxMap::new())?, wire);
    assert_eq!(packet.field_bits("liquids/1/amount"), Some(96..104));
    let data = row(&packet);
    assert_eq!(data["liquids"][1]["tile_x"], 8);
    assert_eq!(data["liquids"][1]["fluid"], "Shimmer");
    let events = activity::collect(&packet).events;
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].path, "liquids/1/amount");
    assert_ne!(events[0].objects, events[1].objects);
    let mut malformed = frame(Opcode::NET_MODULES, &[0]);
    assert!(PacketReader.read(&mut malformed, &CtxMap::new()).is_err());
    let mut incomplete = liquid;
    incomplete.pop();
    assert!(
        process(&ctx, frame(Opcode::NET_MODULES, &incomplete))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn terraria_chat_formats_substitutions_without_reinterpreting_arguments() -> anyhow::Result<()>
{
    let ctx = SharedContext::default();
    let sender = process(&ctx, player(7, "Luna")).await?;
    // NetTextModule: author, format string, two literal arguments, RGB.
    let mut chat = vec![1, 0, 7, 1];
    chat.extend(b"\x07{0} {1}\x02\x00\x03{1}\x00\x02ok");
    let end = chat.len() - 2;
    chat.extend([90, 120, 240]);
    let packet = process(&ctx, frame(Opcode::NET_MODULES, &chat)).await?;
    assert_eq!(row(&packet)["text"], "{1} ok");
    assert_eq!(row(&packet)["object_id"], row(&sender)["object_id"]);
    for i in 0..3 {
        assert_eq!(
            packet.field_bits(&format!("color/{i}")),
            Some((end + i) * 8..(end + i + 1) * 8)
        );
    }
    let event = &activity::collect(&packet).events[0];
    assert!(event.text.contains("Luna") && event.text.contains("{1} ok"));
    assert_eq!(event.path, "message/text");
    // A chain of recursive substitutions beyond the local depth bound.
    let mut nested = vec![1, 0, 255];
    for _ in 0..18 {
        nested.extend([2, 0, 1]);
    }
    nested.extend([0, 0, 0, 0, 0]);
    assert!(
        process(&ctx, frame(Opcode::NET_MODULES, &nested))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn terraria_controls_keep_optional_coordinates_aligned() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let mut body = vec![7, 0, 0x84, 0x40, 0x20, 1]; // Velocity, mount, both potion points and camera
    for v in [16f32, 24., 1., -2.] {
        body.extend(v.to_le_bytes());
    }
    body.extend(9u16.to_le_bytes());
    for v in [32f32, 48., 64., 80., 96., 112.] {
        body.extend(v.to_le_bytes());
    }
    let packet = process(&ctx, frame(Opcode::PLAYER_CONTROLS, &body)).await?;
    assert_eq!(packet.field_bits("mount"), Some(176..192));
    assert_eq!(packet.field_bits("camera/1"), Some(352..384));
    assert_eq!(row(&packet)["return_home"][0], 64.);
    let updated = process(&ctx, movement(7, 28.)).await?;
    assert!(updated.field_bits("velocity_x").is_none());
    let data = row(&updated);
    assert_eq!(data["velocity_x"], 0);
    assert!(data["name"].as_str().unwrap().contains("28.0"));
    let source = Processors.object_source().unwrap();
    let card = (source.inspect)(&*ctx.read().await, data["object_id"].as_u64().unwrap()).unwrap();
    assert!(card["mount"].is_null() && card["camera"].is_null());
    Ok(())
}

#[tokio::test]
async fn terraria_npc_generation_and_optional_health_do_not_reuse_names() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let first = process(&ctx, guide(3, 10, 8.)).await?;
    let id = row(&first)["object_id"].as_u64().unwrap();
    let mut title = 3u16.to_le_bytes().to_vec();
    title.extend(b"\x05Trent");
    title.extend(0i32.to_le_bytes());
    let named = process(&ctx, frame(Opcode::TOWN_NPC_INFO, &title)).await?;
    assert_eq!(row(&named)["name"], "Trent (Guide)");
    // The slot and generation are unchanged. Only AI[2] is present and
    // the HP value uses the two-byte form with a leading width tag.
    let mut body = guide(3, 10, 12.)[3..].to_vec();
    body[20] = 0x10;
    body.splice(22..22, 1f32.to_le_bytes());
    body.push(2);
    body.extend(220i16.to_le_bytes());
    let hp = process(&ctx, frame(Opcode::SYNC_NPC, &body)).await?;
    assert_eq!(hp.field_bits("npc_type"), Some(208..224));
    assert_eq!(row(&hp)["life"], 220);
    assert_eq!(row(&hp)["name"], "Trent (Guide)");
    let next = process(&ctx, guide(3, 11, 16.)).await?;
    assert_ne!(row(&next)["object_id"], id);
    assert_eq!(row(&next)["name"], "Guide");
    let source = Processors.object_source().unwrap();
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    body[1] = 11;
    body.truncate(28);
    body.extend([1, 0]); // Single-byte life of zero releases this NPC slot
    let removed = process(&ctx, frame(Opcode::SYNC_NPC, &body)).await?;
    assert_eq!(row(&removed)["change"], "left");
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn terraria_projectile_and_hit_reference_the_correct_participants() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let owner = process(&ctx, player(7, "Luna")).await?;
    let owner_id = row(&owner)["object_id"].as_u64().unwrap();
    let key = 7u32 | (1000 << 8) | (123 << 18);
    let mut shot = key.to_le_bytes().to_vec();
    for v in [16f32, 20., 2., -3.] {
        shot.extend(v.to_le_bytes());
    }
    shot.extend(1i16.to_le_bytes()); // Wooden Arrow
    shot.extend([0x15, 1]); // First AI, extension for third AI and damage
    shot.extend(1f32.to_le_bytes());
    shot.extend(31i16.to_le_bytes());
    shot.extend(4f32.to_le_bytes());
    let packet = process(&ctx, frame(Opcode::SYNC_PROJECTILE, &shot)).await?;
    let data = row(&packet);
    assert_eq!(data["spawner"], 7);
    assert_eq!(data["index"], 1000);
    assert_eq!(data["generation"], 123);
    assert_eq!(data["ai_2"], 4.);
    assert_eq!(packet.field_bits("damage"), Some(224..240));
    assert!(
        activity::collect(&packet).events[0]
            .objects
            .contains(&owner_id)
    );
    let target = process(&ctx, player(8, "Nova")).await?;
    // PvP hit with both the attacking player and the projectile type.
    let mut hit = vec![8, 0x11];
    hit.extend(7i16.to_le_bytes());
    hit.extend(1i16.to_le_bytes());
    hit.extend(23i16.to_le_bytes());
    hit.extend([2, 2, 255]);
    let damage = process(&ctx, frame(Opcode::PLAYER_HURT_V2, &hit)).await?;
    let event = &activity::collect(&damage).events[0];
    assert!(event.objects.contains(&owner_id));
    assert!(
        event
            .objects
            .contains(&row(&target)["object_id"].as_u64().unwrap())
    );
    assert_eq!(damage.field_bits("damage"), Some(48..64));
    let end = process(&ctx, frame(Opcode::KILL_PROJECTILE, &shot[..12])).await?;
    assert_eq!(row(&end)["object_id"], data["object_id"]);
    assert_eq!(row(&end)["change"], "destroyed");
    let source = Processors.object_source().unwrap();
    assert_eq!((source.list)(&*ctx.read().await).len(), 2);
    Ok(())
}

#[tokio::test]
async fn terraria_tiles_keep_individual_offsets_and_reject_partial_areas() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    // Two cells at the same X. A torch includes a frame, dirt omits it.
    let mut area = vec![10, 0, 20, 0, 1, 2, 0];
    area.extend([1, 0, 0, 4, 0, 18, 0, 0, 0]);
    area.extend([1, 0, 0, 0, 0]);
    let packet = process(&ctx, frame(Opcode::AREA_TILE_CHANGE, &area)).await?;
    assert_eq!(packet.field_bits("tiles/1/tile_type"), Some(152..168));
    let cells = &row(&packet)["tiles"];
    assert_eq!(cells[1]["tile_y"], 21);
    assert_ne!(cells[0]["object_id"], cells[1]["object_id"]);
    let events = activity::collect(&packet).events;
    assert_eq!(events[1].path, "tiles/1/flags");
    let source = Processors.object_source().unwrap();
    area[0] = 11;
    area.pop();
    assert!(
        process(&ctx, frame(Opcode::AREA_TILE_CHANGE, &area))
            .await
            .is_err()
    );
    // Decoding is atomic. No objects at X=11 were retained.
    assert_eq!((source.list)(&*ctx.read().await).len(), 2);
    Ok(())
}

#[test]
fn terraria_nested_chat_has_a_rendering_limit() -> anyhow::Result<()> {
    // This small message expands to 4^12 bytes without a local budget.
    let mut bytes = Vec::new();
    for _ in 0..12 {
        bytes.extend(b"\x01\x0c{0}{0}{0}{0}\x01");
    }
    bytes.extend(b"\x00\x01X");
    let text = fields::NetworkText::read_le(&mut Cursor::new(bytes))?;
    assert_eq!(text.display(), "{0}{0}{0}{0}");
    Ok(())
}

#[tokio::test]
async fn terraria_inventory_empty_slots_and_dropped_items_have_separate_lifetimes()
-> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let owner = process(&ctx, player(7, "Luna")).await?;
    let id = row(&owner)["object_id"].as_u64().unwrap();
    // Inventory slot 7 contains three torches. A repeated sync is not a pickup.
    let slot = frame(Opcode::SYNC_EQUIPMENT, &[7, 7, 0, 3, 0, 0, 8, 0, 0]);
    let first = process(&ctx, slot.clone()).await?;
    assert_eq!(row(&first)["object_id"], id);
    assert_eq!(row(&first)["item_name"], "Torch");
    assert!(
        activity::collect(&process(&ctx, slot).await?)
            .events
            .is_empty()
    );
    let mut drop = 7u16.to_le_bytes().to_vec();
    for v in [32f32, 48., 0., 1.] {
        drop.extend(v.to_le_bytes());
    }
    drop.extend(2i16.to_le_bytes()); // Stack
    drop.extend([0, 12]); // No prefix, both shimmer and enemy delay components
    drop.extend(8i16.to_le_bytes());
    drop.push(1);
    drop.extend(0.5f32.to_le_bytes());
    drop.push(12);
    let item = process(&ctx, frame(Opcode::SYNC_ITEM, &drop)).await?;
    let item_id = row(&item)["object_id"].as_u64().unwrap();
    assert_ne!(id, item_id);
    assert_eq!(item.field_bits("enemy_delay_ticks"), Some(232..240));
    assert_eq!(row(&item)["name"], "Torch");
    let clear = frame(Opcode::SYNC_EQUIPMENT, &[7, 7, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(row(&process(&ctx, clear).await?)["previous_item"], "Torch");
    let source = Processors.object_source().unwrap();
    let inspect = source.inspect;
    assert_eq!(inspect(&*ctx.read().await, item_id).unwrap()["stack"], 2);
    process(&ctx, frame(Opcode::SYNC_ITEM_DESPAWN, &7u16.to_le_bytes())).await?;
    assert!(inspect(&*ctx.read().await, item_id).is_none());
    let reused = process(&ctx, frame(Opcode::SYNC_ITEM, &drop)).await?;
    assert_ne!(row(&reused)["object_id"], item_id);
    assert_eq!(inspect(&*ctx.read().await, id).unwrap()["name"], "Luna");
    Ok(())
}

fn tile_section(data: &[u8]) -> anyhow::Result<Vec<u8>> {
    use flate2::{Compression, write::DeflateEncoder};
    use std::io::Write;

    let mut deflate = DeflateEncoder::new(Vec::new(), Compression::fast());
    deflate.write_all(data)?;
    Ok(frame(Opcode::TILE_SECTION, &deflate.finish()?))
}

#[tokio::test]
async fn terraria_section_requires_valid_runs_and_complete_furniture() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let mut body = vec![0; 8]; // Origin
    body.extend([2, 0, 1, 0]); // 2 × 1
    body.extend([0x42, 4, 0, 0, 18, 0, 1]); // Torch frame (0,18), repeated once
    body.extend(0u16.to_le_bytes()); // Chest count
    body.extend(1u16.to_le_bytes()); // One sign at tile (1,0)
    body.extend([2, 0, 1, 0, 0, 0]);
    body.extend(b"\x04Camp");
    body.extend(0u16.to_le_bytes()); // Tile entity count
    let mut bad = body.clone();
    bad[18] = 2; // The repeat count does not include the first tile.
    assert!(process(&ctx, tile_section(&bad)?).await.is_err());
    assert!(
        process(&ctx, tile_section(&body[..body.len() - 1])?)
            .await
            .is_err()
    );
    let source = Processors.object_source().unwrap();
    assert!((source.list)(&*ctx.read().await).is_empty());
    let packet = process(&ctx, tile_section(&body)?).await?;
    assert_eq!(packet.content.body, body);
    assert_eq!(packet.field_bits("signs/0/text"), Some(232..272));
    assert_eq!(row(&packet)["tile_data"]["blocks"], 2);
    let events = activity::collect(&packet).events;
    assert_eq!(events[1].path, "signs/0/text");
    assert!(events[1].object_only);
    assert!((source.list)(&*ctx.read().await)[0].name.contains("Camp"));
    Ok(())
}

#[tokio::test]
async fn terraria_tile_edits_keep_failed_hits_out_of_object_state() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let change = |action, value| {
        frame(
            Opcode::TILE_MANIPULATION,
            &[action, 10, 0, 20, 0, value, 0, 0],
        )
    };
    let placed = process(&ctx, change(1, 4)).await?;
    assert_eq!(row(&placed)["opcode_meaning"], "Place tile");
    assert!(placed.field_bits("opcode_meaning").is_none());
    let id = row(&placed)["object_id"].as_u64().unwrap();
    let source = Processors.object_source().unwrap();
    let before = (source.inspect)(&*ctx.read().await, id);
    let failed = process(&ctx, change(0, 1)).await?;
    assert_eq!(row(&failed)["failed"], true);
    assert_eq!(before, (source.inspect)(&*ctx.read().await, id));
    let removed = process(&ctx, change(0, 0)).await?;
    assert_eq!(row(&removed)["change"], "destroyed");
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    Ok(())
}

#[test]
fn terraria_config_uses_utf16_name_limit_and_excludes_private_packets() -> anyhow::Result<()> {
    let mut config: Config =
        ConfigParser::parse_from_string(include_str!("connection.toml").into())?;
    config.connection.name = "🦑".repeat(10); // 20 UTF-16 code units
    config.validate()?;
    config.connection.name.push('x');
    assert!(config.validate().is_err());
    let profile = TerrariaPlugin::default().session_profile().unwrap();
    for code in [
        Opcode::SEND_PASSWORD,
        Opcode::CLIENT_UUID,
        Opcode::HOST_TOKEN,
        Opcode::SERVER_INFO,
        Opcode::PLAYER_PLATFORM_INFO,
        Opcode::SOCIAL_HANDSHAKE,
    ] {
        let mut packet = Packet::default();
        packet.set_opcode(PacketOpcode::U8(code));
        assert!(!(profile.allowed)(&packet));
    }
    Ok(())
}

#[tokio::test]
async fn terraria_display_hat_rack_keeps_sparse_slots_from_a_section() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let inspect = Processors.object_source().unwrap().inspect;
    let mut section = vec![0; 8]; // Origin
    section.extend([1, 0, 1, 0, 0]); // One empty tile
    section.extend([0, 0, 0, 0, 1, 0]); // No chests or signs, one tile entity
    section.extend([5, 6, 0, 0, 0, 0, 0, 0, 0]); // Hat rack 6 at (0, 0)
    section.push(0b0110); // Right hat and left dye, in that order
    for ty in [89i16, 1007] {
        // Copper helmet, red dye
        section.extend(ty.to_le_bytes());
        section.extend([0, 1, 0]); // Prefix, stack
    }
    let packet = process(&ctx, tile_section(&section)?).await?;
    let id = row(&packet)["entities"][0]["object_id"].as_u64().unwrap();
    let change = |slot, ty: u8| {
        // Player 7 edits entity 6. Here the stack precedes the prefix.
        frame(
            Opcode::HAT_RACK_ITEM,
            &[7, 6, 0, 0, 0, slot, ty, 0, u8::from(ty != 0), 0, 0],
        )
    };
    let update = process(&ctx, change(1, 90)).await?;
    assert_eq!(row(&update)["object_id"], id);
    let card = inspect(&*ctx.read().await, id).unwrap();
    assert_eq!(card["items"][1]["item_type"], 90);
    assert_eq!(card["items"][2]["item_name"], "Red Dye");
    assert_eq!(
        packet.field_bits("entities/0/items/1/item_type"),
        Some(232..248)
    );
    assert!(packet.field_bits("entities/0/items/0/item_type").is_none());
    assert_eq!(update.field_bits("item_type"), Some(48..64));
    assert_eq!(activity::collect(&update).events[0].path, "item_type");
    process(&ctx, change(0, 91)).await?;
    let removed = process(&ctx, change(1, 0)).await?;
    assert_eq!(row(&removed)["previous_item"], "Iron Helmet");
    let card = inspect(&*ctx.read().await, id).unwrap();
    assert_eq!(card["hat_mask"], 0b0101);
    assert_eq!(card["items"][0]["item_type"], 91);
    assert!(card["items"][1].is_null());
    assert_eq!(card["items"][2]["item_name"], "Red Dye");
    assert!(card.get("item_name").is_none() && card.get("item_type").is_none());
    Ok(())
}

#[tokio::test]
async fn terraria_display_mannequin_separates_equipment_dyes_misc_and_pose() -> anyhow::Result<()> {
    let ctx = SharedContext::default();
    let inspect = Processors.object_source().unwrap().inspect;
    let mut doll = vec![9, 0, 0, 0, 1, 3, 10, 0, 20, 0]; // Mannequin 9 at (10, 20)
    doll.extend([1, 0, 2, 0b111]); // Head, ninth gear and dye, misc, pose 2
    // Copper helmet, Slimy Saddle, red dye and a wooden sword.
    for ty in [89i16, 2430, 1007, 24] {
        doll.extend(ty.to_le_bytes());
        doll.extend([0, 1, 0]); // Prefix, stack
    }
    let initial = process(&ctx, frame(Opcode::TILE_ENTITY_SHARING, &doll)).await?;
    let id = row(&initial)["object_id"].as_u64().unwrap();
    let change = |slot, command, ty: i16| {
        let mut body = vec![7, 9, 0, 0, 0, slot, command];
        body.extend(ty.to_le_bytes());
        body.extend([u8::from(ty != 0), 0, 0]);
        frame(Opcode::DISPLAY_DOLL_ITEM, &body)
    };
    process(&ctx, change(8, 0, 0)).await?; // Remove ninth gear
    process(&ctx, change(0, 1, 1015)).await?; // Blue dye for headgear
    process(&ctx, change(0, 3, 0)).await?; // Remove misc
    let card = inspect(&*ctx.read().await, id).unwrap();
    assert_eq!(card["pose"], 2);
    assert_eq!(card["gear_mask"], 1);
    assert_eq!(card["dye_mask"], 1);
    assert_eq!(card["extra"], 4);
    assert_eq!(card["items"][0]["item_type"], 89);
    assert!(card["items"][8].is_null() && card["items"][18].is_null());
    assert_eq!(card["items"][9]["item_name"], "Blue Dye");
    assert_eq!(card["items"][17]["item_name"], "Red Dye");
    let pose = frame(Opcode::DISPLAY_DOLL_ITEM, &[7, 9, 0, 0, 0, 0, 2, 4]);
    process(&ctx, pose).await?;
    let posed = inspect(&*ctx.read().await, id).unwrap();
    assert_eq!(posed["pose"], 4);
    assert_eq!(posed["items"], card["items"]);
    assert!(posed.get("item_name").is_none());
    // An out-of-range gear slot must not alias the first dye.
    process(&ctx, change(9, 0, 0)).await?;
    assert_eq!(inspect(&*ctx.read().await, id).unwrap(), posed);
    // A fresh snapshot replaces slot state without displacing the pin.
    process(&ctx, frame(Opcode::TILE_ENTITY_SHARING, &doll)).await?;
    assert_eq!(
        inspect(&*ctx.read().await, id).unwrap()["items"],
        row(&initial)["items"]
    );
    Ok(())
}

#[tokio::test]
async fn terraria_tile_removal_preserves_the_other_layer_and_pin() -> anyhow::Result<()> {
    let source = Processors.object_source().unwrap();
    let change = |action| frame(Opcode::TILE_MANIPULATION, &[action, 10, 0, 20, 0, 0, 0, 0]);
    // A painted torch in front of a painted stone wall. Keep the red wire
    // and only the remaining layer's paint, visibility and lighting bits.
    let mut area = vec![10, 0, 20, 0, 1, 1, 0];
    area.extend([0x15, 0x0c, 0x0f, 1, 2]);
    area.extend(4u16.to_le_bytes()); // Torch
    area.extend([18, 0, 0, 0]); // Frame
    area.extend(1u16.to_le_bytes()); // Stone wall
    for action in [0, 4, 20, 2] {
        let ctx = SharedContext::default();
        let initial = process(&ctx, frame(Opcode::AREA_TILE_CHANGE, &area)).await?;
        let id = row(&initial)["tiles"][0]["object_id"].as_u64().unwrap();
        let update = process(&ctx, change(action)).await?;
        assert_eq!(row(&update)["object_id"], id);
        let event = &activity::collect(&update).events[0];
        assert!(matches!(event.transition, ActivityTransition::Other));
        assert_eq!(event.objects, [id]);
        let card = (source.inspect)(&*ctx.read().await, id).unwrap();
        if action == 2 {
            assert_eq!(card["tile_type"], 4);
            assert_eq!(card["paint"], 1);
            assert!(card["wall_type"].is_null() && card["wall_paint"].is_null());
            assert_eq!(
                (
                    card["flags"].as_u64(),
                    card["extra"].as_u64(),
                    card["coatings"].as_u64()
                ),
                (Some(0x11), Some(4), Some(5))
            );
        } else {
            assert_eq!(card["name"], "Stone wall at (10, 20)");
            assert_eq!(card["wall_type"], 1);
            assert_eq!(card["wall_paint"], 2);
            assert!(
                card["tile_type"].is_null() && card["frame"].is_null() && card["paint"].is_null()
            );
            assert_eq!(
                (
                    card["flags"].as_u64(),
                    card["extra"].as_u64(),
                    card["coatings"].as_u64()
                ),
                (Some(0x14), Some(8), Some(10))
            );
        }
        let last = process(&ctx, change(if action == 2 { 0 } else { 2 })).await?;
        assert_eq!(row(&last)["change"], "destroyed");
        assert!((source.inspect)(&*ctx.read().await, id).is_none());
    }
    // A replacement snapshot can also drop the wall without an explicit
    // break-wall action. The prior stone wall must not survive as a label.
    let ctx = SharedContext::default();
    process(&ctx, frame(Opcode::AREA_TILE_CHANGE, &area)).await?;
    let dirt = [10, 0, 20, 0, 1, 1, 0, 1, 0, 0, 0, 0];
    process(&ctx, frame(Opcode::AREA_TILE_CHANGE, &dirt)).await?;
    let only = (source.list)(&*ctx.read().await)[0].id;
    let card = (source.inspect)(&*ctx.read().await, only).unwrap();
    assert!(card["wall_name"].is_null());
    process(&ctx, change(0)).await?;
    assert!((source.list)(&*ctx.read().await).is_empty());
    Ok(())
}
