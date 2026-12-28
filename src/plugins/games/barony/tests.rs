use serde_json::{Value, json};

use super::fixtures::{HOST, keepalive, safe};
use super::*;

pub(super) fn context() -> SharedContext {
    let mut ctx = CtxMap::default();
    for mut processor in Processors.get_processors() {
        processor.init(&mut ctx).unwrap();
    }
    Arc::new(RwLock::new(ctx))
}

pub(super) async fn receive(ctx: &SharedContext, data: &[u8]) -> (Packet, Vec<HandlerOutput>) {
    let mut packet = PacketReader
        .read(&mut data.to_vec(), &*ctx.read().await)
        .unwrap();
    let mut outputs = vec![];
    for mut processor in Processors.get_processors() {
        if let Some(batch) = processor.process(&mut packet, ctx.clone()).await.unwrap() {
            outputs.extend(batch);
        }
    }
    (packet, outputs)
}

async fn incoming(data: &[u8]) -> Packet {
    receive(&context(), data).await.0
}

pub(super) fn outgoing(bytes: &[u8]) -> anyhow::Result<Packet> {
    let ctx = CtxMap::new();
    let mut packet = frame::read(bytes, PacketType::Outgoing);
    for processor in Processors.get_processors() {
        processor.inspect_outgoing(&mut packet, &ctx)?;
    }
    Ok(packet)
}

#[tokio::test]
async fn safe_keeps_both_tags_in_the_header_and_only_fields_in_the_body() {
    let bytes = safe(HOST, 42, &keepalive(HOST));
    let packet = incoming(&bytes).await;
    let json: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(json["sequence"], 42);
    assert_eq!(packet.metadata.packet_name, "SAFE/KPAL");
    assert_eq!(
        <&str>::try_from(&packet.metadata.opcode).unwrap(),
        "SAFE/KPAL"
    );
    assert!(json.get("opcode").is_none());
    assert!(json["packet"].get("opcode").is_none());
    assert_eq!(
        json["opcode_meaning"],
        "Deliver a packet reliably using a sequence number"
    );
    assert_eq!(
        json["packet"]["opcode_meaning"],
        "Keep the connection alive"
    );
    // Sender, sequence and the inner keepalive slot are the only six body bytes.
    let mut body = vec![HOST];
    body.extend(42_u32.to_be_bytes());
    body.push(HOST);
    assert_eq!(packet.content.body, body);
    assert_eq!(packet.field_bits("sender"), Some(0..8));
    assert_eq!(packet.field_bits("sequence"), Some(8..40));
    assert_eq!(packet.field_bits("packet/player"), Some(40..48));
    for key in [
        "opcode",
        "opcode_meaning",
        "packet/opcode",
        "packet/opcode_meaning",
    ] {
        assert_eq!(packet.field_bits(key), None, "{key}");
    }
    assert_eq!(packet.metadata.packet_size, bytes.len());
}

#[tokio::test]
async fn signed_fixed_point_coordinates_are_decoded() {
    // Server position corrections use signed 16-bit coordinates scaled by 32.
    let mut bytes = b"PMOV".to_vec();
    bytes.extend((-32_i16).to_be_bytes());
    bytes.extend(64_i16.to_be_bytes());
    let packet = incoming(&bytes).await;
    let json: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert!(json.get("opcode").is_none());
    assert_eq!(json["opcode_meaning"], "Correct the player's position");
    assert_eq!(packet.content.body, bytes[4..]);
    assert_eq!(packet.field_bits("opcode_meaning"), None);
    assert_eq!(packet.field_bits("x"), Some(0..16));
    assert_eq!(packet.field_bits("y"), Some(16..32));
    assert_eq!(json["x"], -1.0);
    assert_eq!(json["y"], 2.0);
}

#[tokio::test]
async fn short_effect_list_preserves_the_unpaired_byte_after_a_safe_header() {
    // Entity 17 has effects 0 and 159. The datagram ends before the
    // second strength byte. Only the complete pair should be decoded.
    let mut effects = b"EFFE".to_vec();
    effects.extend(17_u32.to_be_bytes());
    let mut mask = [0_u8; 20];
    mask[0] = 1;
    mask[19] = 0x80;
    effects.extend(mask);
    effects.push(2); // Declared strength pairs.
    effects.extend([0, 3, 159]);
    let frame = incoming(&safe(HOST, 42, &effects)).await;
    let fields: Value = serde_json::from_str(&frame.content.json).unwrap();
    let inner = &fields["packet"];
    assert_eq!(inner["active_effects"], json!([0, 159]));
    assert_eq!(
        inner["effect_strengths"],
        json!([{"effect": 0, "strength": 3}])
    );
    assert_eq!(inner["truncated_strengths"], true);
    assert_eq!(inner["payload_hex"], "9F");
    // Sender + sequence (5), UID (4), effect mask (20), count (1), pair (2).
    assert_eq!(frame.field_bits("packet/payload_hex"), Some(256..264));
}

#[tokio::test]
async fn known_tag_with_opaque_payload_still_explains_the_message() {
    let packet = incoming(b"SACHexample\0").await;
    let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(fields["opcode_meaning"], "Unlock a Steam achievement");
    assert_eq!(fields["decoded"], false);
    assert_eq!(packet.content.body, b"example\0");
    assert_eq!(packet.field_bits("payload_hex"), Some(0..64));
}

#[tokio::test]
async fn unknown_and_truncated_datagrams_are_not_lost() {
    for bytes in [
        b"".as_slice(),
        b"AB".as_slice(),
        b"SAFE\x00".as_slice(),
        b"WXYZ\x01\x02".as_slice(),
        b"\xffBADdata".as_slice(),
    ] {
        let packet = incoming(bytes).await;
        let header = match &packet.metadata.opcode {
            PacketOpcode::Text(tag) => tag.as_bytes(),
            PacketOpcode::Raw(raw) => raw.as_slice(),
            other => panic!("missing header for {bytes:?}: {other:?}"),
        };
        assert_eq!([header, &packet.content.body].concat(), bytes);
        let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
        assert!(fields.get("opcode").is_none());
        if !bytes.starts_with(b"SAFE") {
            assert!(fields.get("opcode_meaning").is_none());
        }
        assert_eq!(packet.metadata.packet_size, bytes.len());
    }
}

#[tokio::test]
async fn real_capture_door_and_gate_sequence_preserves_the_payload() {
    let ctx = context();
    // Source: private LAN capture, 43.332 s and 52.283 s.
    for (sound, x, y, uid, skill, value, volume, expected) in [
        (
            56u16,
            232i32,
            280i32,
            120u32,
            0u8,
            1u32,
            64u8,
            "lever.activated",
        ),
        (81, 248, 296, 117, 3, 1, 64, "gate.opened"),
        (81, 264, 296, 114, 3, 1, 64, "gate.opened"),
        (21, 152, 424, 121, 3, 2, 96, "door.opened"),
        (22, 152, 429, 121, 3, 0, 96, "door.closed"),
    ] {
        let mut snd = b"SNDP".to_vec();
        snd.extend_from_slice(&x.to_be_bytes());
        snd.extend_from_slice(&y.to_be_bytes());
        snd.extend_from_slice(&sound.to_be_bytes());
        snd.push(volume);
        receive(&ctx, &snd).await;
        let mut raw = b"ENTS".to_vec();
        raw.extend_from_slice(&uid.to_be_bytes());
        raw.push(skill);
        raw.extend_from_slice(&value.to_be_bytes());
        let p = receive(&ctx, &raw).await.0;
        let j: Value = serde_json::from_str(&p.content.json).unwrap();
        assert_eq!(p.content.body, raw[4..]);
        assert_eq!(p.metadata.packet_name, "ENTS");
        assert!(j.get("opcode").is_none());
        assert_eq!(j["event"]["type"], expected);
        assert_eq!(j["event"]["object_uid"], uid);
        assert_eq!(j["event"]["confidence"], "inferred");
        let projected = Processors.activity_source().unwrap()(&p);
        assert!(projected.events[0].text.contains("(inferred)"));
        assert!(projected.events[0].objects.contains(&u64::from(uid)));
    }
}

#[test]
fn each_supported_payload_has_one_handler_in_both_envelopes() {
    use super::opcodes::Opcode;
    let ctx = CtxMap::default();
    let mut processors = Processors.get_processors();
    // Event annotation also runs for opaque payloads. SAFE adds a receipt
    // handler without changing which processor owns the inner layout.
    let mut count = |opcode: PacketOpcode| {
        processors
            .iter_mut()
            .map(|p| p.get_handlers(&opcode, &ctx).unwrap().len())
            .sum::<usize>()
    };
    let opaque = count("WXYZ".into());
    assert_eq!(opaque, 1);
    let mut typed = 0;
    for &tag in Opcode::ALL {
        let direct = count(tag.into());
        assert!((opaque..=opaque + 1).contains(&direct), "{tag}");
        assert_eq!(count(format!("SAFE/{tag}").into()), direct + 1, "{tag}");
        typed += direct - opaque;
    }
    assert_eq!(
        typed, 104,
        "incoming payload layouts, excluding the SAFE header"
    );
}

#[tokio::test]
async fn bounty_list_and_individual_uids_share_the_same_body() {
    // The count byte covers the two big-endian target UIDs that follow.
    let mut body = b"BNTY".to_vec();
    body.extend([1, 2]);
    body.extend(512_u32.to_be_bytes());
    body.extend(1024_u32.to_be_bytes());
    let packet = incoming(&safe(HOST, 5, &body)).await;
    assert_eq!(packet.field_bits("packet/target_uids"), Some(56..120));
    assert_eq!(packet.field_bits("packet/target_uids/0"), Some(56..88));
    assert_eq!(packet.field_bits("packet/target_uids/1"), Some(88..120));
    let events = Processors.activity_source().unwrap()(&packet).events;
    assert_eq!(events[0].objects, [512]);
    assert_eq!(events[1].objects, [1024]);
    assert_eq!(events[1].path, "packet/target_uids/1");
}

#[cfg(feature = "replay")]
#[tokio::test]
async fn fast_replay_respects_the_recorded_sound_window() {
    use crate::plugins::utils::replay::ReplayTime;
    let ctx = context();
    let mut sound = b"SNDP".to_vec();
    sound.extend(152_i32.to_be_bytes());
    sound.extend(424_i32.to_be_bytes());
    sound.extend(21_u16.to_be_bytes()); // Door opening.
    sound.push(96);
    ctx.write().await.insert(ReplayTime(100));
    receive(&ctx, &sound).await;
    // One second later the sound is too old to identify this unknown UID.
    let mut update = b"ENTS".to_vec();
    update.extend(121_u32.to_be_bytes());
    update.push(3);
    update.extend(2_u32.to_be_bytes());
    ctx.write().await.insert(ReplayTime(1100));
    let packet = receive(&ctx, &update).await.0;
    let fields: Value = serde_json::from_str(&packet.content.json).unwrap();
    assert_eq!(fields["event"]["type"], "entity.skill_updated");
}
