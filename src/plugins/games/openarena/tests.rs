use super::config::Config;
use super::huffman::Writer;
use super::network::{self, PacketReader, PacketSerializer};
use super::opcodes::{ConnectionlessOpcode, ServerOpcode as Opcode};
use super::world::GameState;
use super::{Phase, Processors, Session, world};
use crate::client::prelude::*;
use anyhow::Result;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;

mod activity;
mod entities;
mod maps;
mod spectator;

fn session(legacy: bool) -> Session {
    let mut config: Config = toml::from_str(include_str!("connection.toml")).unwrap();
    config.game.legacy = legacy;
    let mut session = Session::new(Arc::new(config));
    session.nonce = 123;
    session.phase = Phase::Connected;
    session.challenge = 77;
    session
}

fn context(session: Session) -> CtxMap {
    let mut ctx = CtxMap::new();
    ctx.insert(session);
    ctx
}

// Run the same processor chain as live traffic. A datagram may change its
// displayed opcode while it is being decoded, but must be handled only once.
async fn dispatch(packet: &mut Packet, ctx: Arc<RwLock<CtxMap>>) -> Result<Vec<HandlerOutput>> {
    let mut outputs = Vec::new();
    for mut processor in Processors.get_processors() {
        if let Some(events) = processor.process(packet, ctx.clone()).await? {
            outputs.extend(events);
        }
    }
    Ok(outputs)
}

#[test]
fn handshake_notices_and_sequenced_data_have_disjoint_routes() -> Result<()> {
    let mut processors = Processors.get_processors();
    let ctx = CtxMap::default();
    let count = |processors: &mut Vec<Box<dyn Processor>>, opcode: PacketOpcode| -> Result<usize> {
        let mut handlers = 0;
        for processor in processors {
            handlers += processor.get_handlers(&opcode, &ctx)?.len();
        }
        Ok(handlers)
    };
    for &command in ConnectionlessOpcode::ALL {
        let client_only = matches!(
            command,
            ConnectionlessOpcode::GET_CHALLENGE | ConnectionlessOpcode::CONNECT
        );
        assert_eq!(
            count(&mut processors, command.into())?,
            usize::from(!client_only),
            "{command}"
        );
    }
    assert_eq!(count(&mut processors, "custom_notice".into())?, 1);
    assert_eq!(count(&mut processors, PacketOpcode::None)?, 1);
    // Service opcodes belong to the bit stream. They never start a second
    // top-level packet when the channel processor updates the header.
    for &opcode in Opcode::ALL {
        assert_eq!(count(&mut processors, opcode.into())?, 0, "{opcode}");
    }
    Ok(())
}

fn fragment(seq: u32, start: u16, bytes: &[u8]) -> Vec<u8> {
    let mut datagram = (seq | 1 << 31).to_le_bytes().to_vec();
    datagram.extend(start.to_le_bytes());
    datagram.extend((bytes.len() as u16).to_le_bytes());
    datagram.extend(bytes);
    datagram
}

#[test]
fn fragments_are_contiguous_bounded_and_isolated_by_sequence() -> Result<()> {
    let mut reader = PacketReader::default();
    let mut buf = Vec::new();
    let ctx = context(session(true));
    let chunk = fragment(1, 0, &[1; 1300]);
    let tail = fragment(1, 1300, &[2, 3]);
    let gap = fragment(1, 1301, &[3]);
    for datagram in [tail.as_slice(), &chunk, &chunk, &gap, &tail[..8]] {
        reader.append(&mut buf, datagram, &ctx)?;
        assert!(buf.is_empty());
    }
    reader.append(&mut buf, &tail, &ctx)?;
    assert_eq!(buf.len(), 1306);
    assert_eq!(&buf[4..1304], &[1; 1300]);
    assert_eq!(&buf[1304..], &[2, 3]);
    buf.clear();
    reader.append(&mut buf, &fragment(2, 0, &[4; 1300]), &ctx)?;
    reader.append(&mut buf, &tail, &ctx)?;
    reader.append(&mut buf, &fragment(3, 0, &[5; 1300]), &ctx)?;
    assert!(buf.is_empty());
    reader.append(&mut buf, &fragment(3, 1300, &[]), &ctx)?;
    assert_eq!(&buf[..4], &3u32.to_le_bytes());
    assert_eq!(&buf[4..], &[5; 1300]);
    Ok(())
}

#[test]
fn modern_channel_validates_check_and_ignores_stale_datagrams() -> Result<()> {
    let mut session = session(false);
    session.incoming = 6;
    let mut reader = PacketReader::default();
    let mut buf = Vec::new();
    let ctx = context(session);
    for seq in [6u32, 7] {
        let mut bytes = seq.to_le_bytes().to_vec();
        bytes.extend(network::checksum(77, seq).to_le_bytes());
        bytes.push(8);
        for size in 0..bytes.len() {
            reader.append(&mut buf, &bytes[..size], &ctx)?;
            assert!(buf.is_empty());
        }
        bytes[4] ^= 1;
        reader.append(&mut buf, &bytes, &ctx)?;
        assert!(buf.is_empty());
        bytes[4] ^= 1;
        reader.append(&mut buf, &bytes, &ctx)?;
        if seq == 6 {
            assert!(buf.is_empty());
        }
    }
    assert_eq!(buf, [7, 0, 0, 0, 8]);
    Ok(())
}

#[tokio::test]
async fn connectionless_rejection_is_only_actionable_during_handshake() -> Result<()> {
    for phase in [Phase::Challenge, Phase::Connected] {
        let mut s = session(false);
        s.phase = phase;
        let ctx = Arc::new(RwLock::new(context(s)));
        // A text datagram has no channel sequence. A delayed or unrelated
        // notice must not drop an already established spectator connection.
        let mut bytes = b"\xff\xff\xff\xffPrInT\nServer full\0".to_vec();
        let mut packet = PacketReader::default().read(&mut bytes, &*ctx.read().await)?;
        let outputs = dispatch(&mut packet, ctx).await?;
        assert_eq!(packet.metadata.packet_name, "PRINT");
        assert_eq!(packet.content.body, b"Server full\0");
        assert_eq!(field_bytes(&packet, "text"), b"Server full\0");
        let text: Value = serde_json::from_str(&packet.content.json)?;
        assert_eq!(text["text"], "Server full");
        let rejected = outputs.iter().any(|output| {
            matches!(output, HandlerOutput::Requests(requests)
                if requests.iter().any(|r| matches!(r, Request::Drop(_))))
        });
        assert_eq!(rejected, phase == Phase::Challenge);
        assert!(
            outputs
                .iter()
                .all(|output| !matches!(output, HandlerOutput::Packets(_)))
        );
    }
    Ok(())
}

#[tokio::test]
async fn handshake_validates_the_echo_before_sending_connect() -> Result<()> {
    for legacy in [true, false] {
        let mut s = session(legacy);
        s.phase = Phase::Challenge;
        let ctx = Arc::new(RwLock::new(context(s)));
        assert!(
            PacketSerializer
                .disconnect_datagram(&*ctx.read().await)
                .is_none()
        );
        for body in ["77 124 71", "77 123 71", "77"] {
            let mut packet = Packet::default();
            packet.set_opcode("challengeresponse".into());
            packet.set_body(body.as_bytes().to_vec());
            let mut outputs = dispatch(&mut packet, ctx.clone()).await?;
            for (field, part) in ["challenge", "client_challenge", "protocol"]
                .into_iter()
                .zip(body.split_whitespace())
            {
                assert_eq!(field_bytes(&packet, field), part.as_bytes());
            }
            let reply = matches!(outputs.pop(), Some(HandlerOutput::Packets(_)));
            assert_eq!(reply, body == "77 123 71" || (legacy && body == "77"));
        }
    }
    Ok(())
}

#[tokio::test]
async fn connect_response_echoes_the_signed_server_challenge() -> Result<()> {
    // The response echoes the server's signed decimal challenge. The client
    // nonce (123 in this fixture) was only needed for challengeResponse.
    for legacy in [true, false] {
        let mut s = session(legacy);
        s.phase = Phase::Connecting;
        s.challenge = (-77i32) as u32;
        let ctx = Arc::new(RwLock::new(context(s)));
        for (body, accepted) in [("123", false), ("  -77\0", true), ("", legacy)] {
            let mut packet = Packet::default();
            packet.set_opcode(ConnectionlessOpcode::CONNECT_RESPONSE.into());
            packet.set_body(body.as_bytes().to_vec());
            let outputs = dispatch(&mut packet, ctx.clone()).await?;
            let sent = outputs
                .iter()
                .any(|out| matches!(out, HandlerOutput::Packets(_)));
            assert_eq!(sent, accepted);
            let data: Value = serde_json::from_str(&packet.content.json)?;
            if body.is_empty() {
                assert_eq!(data, serde_json::json!({}));
                assert!(packet.metadata.offsets_info.is_empty());
            } else {
                let word = body.trim_end_matches('\0').trim();
                assert_eq!(field_bytes(&packet, "challenge"), word.as_bytes());
                assert_eq!(data, serde_json::json!({"challenge": word.parse::<i32>()?}));
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn userinfo_is_private_except_on_the_wire() -> Result<()> {
    let mut s = session(true);
    s.phase = Phase::Challenge;
    s.qport = 17;
    let cfg = Arc::get_mut(&mut s.config).unwrap();
    cfg.connection.password = "local-test".into();
    let guid = cfg.connection.guid.clone();
    let ctx = Arc::new(RwLock::new(context(s)));
    let mut packet = Packet::default();
    packet.set_opcode("challengeresponse".into());
    packet.set_body(b"77 123 71".to_vec());
    let mut outputs = dispatch(&mut packet, ctx.clone()).await?;
    let Some(HandlerOutput::Packets(batch)) = outputs.pop() else {
        panic!("no CONNECT")
    };
    let connect = &batch[0];
    let display = std::str::from_utf8(&connect.content.body)?;
    let fields: Value = serde_json::from_str(&connect.content.json)?;
    for (name, value) in fields.as_object().unwrap() {
        let text = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        assert_eq!(field_bytes(connect, name), text.as_bytes(), "{name}");
    }
    for secret in [&guid[..], "local-test"] {
        assert!(!display.contains(secret));
        assert!(!connect.content.json.contains(secret));
    }
    let data = PacketSerializer.serialize(connect, &*ctx.read().await)?;
    let raw = format!(
        r#""\protocol\71\qport\17\challenge\77\name\Tentacli\team\spectator\rate\25000\snaps\20\cl_guid\{guid}\password\local-test""#
    );
    assert_eq!(data.len(), connect.metadata.packet_size);
    assert_eq!(
        &data[12..],
        super::huffman::compress_connect(raw.as_bytes())
    );
    Ok(())
}

// Construct the payload of a server message on the modern (unmasked) channel.
fn message(seq: u32, write: impl FnOnce(&mut Writer)) -> Packet {
    let mut body = seq.to_le_bytes().to_vec();
    let mut w = Writer::default();
    w.bits(0, 32);
    write(&mut w);
    w.bits(Opcode::SVC_EOF.into(), 8);
    body.extend(w.finish().0);
    let mut packet = Packet::default();
    packet.set_body(body);
    packet
}

fn snapshot(seq: u32, distance: u32, flags: u32, write: impl FnOnce(&mut Writer)) -> Packet {
    message(seq, |w| write_snapshot(w, seq, distance, flags, write))
}

fn write_snapshot(
    w: &mut Writer,
    seq: u32,
    distance: u32,
    flags: u32,
    write: impl FnOnce(&mut Writer),
) {
    w.bits(Opcode::SVC_SNAPSHOT.into(), 8);
    w.bits(seq * 50, 32);
    w.bits(distance, 8);
    w.bits(flags, 8);
    w.bits(0, 8); // area mask length
    w.bits(0, 8); // player scalar fields
    w.bits(0, 1); // player arrays
    write(w);
    w.bits(world::END.into(), 10); // ENTITYNUM_NONE ends the entity list.
}

fn server_command(w: &mut Writer, number: u32, text: &str) {
    w.bits(Opcode::SVC_SERVER_COMMAND.into(), 8);
    w.bits(number, 32);
    for byte in text.bytes().chain([0]) {
        w.bits(byte.into(), 8);
    }
}

fn in_game() -> Arc<RwLock<CtxMap>> {
    let mut s = session(false);
    let mut game = GameState {
        client_id: 1,
        ..Default::default()
    };
    game.update(545, r"n\Observer\t\3").unwrap();
    game.baselines.insert(
        72,
        Arc::new(serde_json::from_str(r#"{"entity_type":2,"model_index":12,"x":20.0}"#).unwrap()),
    );
    s.game = Some(Arc::new(game));
    Arc::new(RwLock::new(context(s)))
}

// Exercise the normal handler and commit only its SetContext output.
async fn decode(ctx: &Arc<RwLock<CtxMap>>, mut packet: Packet) -> Result<(Packet, Packet, bool)> {
    let mut outputs = dispatch(&mut packet, ctx.clone()).await?;
    let Some(HandlerOutput::Packets(mut replies)) = outputs.pop() else {
        anyhow::bail!("missing reply")
    };
    let Some(HandlerOutput::Requests(requests)) = outputs.pop() else {
        anyhow::bail!("missing update")
    };
    let mut ready = false;
    for req in requests {
        match req {
            Request::SetContext(Some(update)) => update(&mut *ctx.write().await),
            Request::Ready => ready = true,
            _ => anyhow::bail!("unexpected request"),
        }
    }
    let reply = replies.pop().unwrap();
    for message in [&packet, &reply] {
        let json: Value = serde_json::from_str(&message.content.json)?;
        for path in message.metadata.offsets_info.keys() {
            assert!(
                json.pointer(&format!("/{path}")).is_some(),
                "Missing JSON field {path}"
            );
            assert!(
                message.field_bits(path).is_some(),
                "Invalid bit range for {path}"
            );
        }
    }
    Ok((packet, reply, ready))
}

async fn handle(ctx: &Arc<RwLock<CtxMap>>, packet: Packet) -> Result<(Value, Packet, bool)> {
    let (received, reply, ready) = decode(ctx, packet).await?;
    Ok((serde_json::from_str(&received.content.json)?, reply, ready))
}

// Each tuple is a net field index, value and bit width. Zero width encodes
// a float using the short integral form.
fn entity_delta(w: &mut Writer, id: u32, fields: &[(usize, u32, usize)]) {
    w.bits(id, 10);
    w.bits(0, 1);
    w.bits(1, 1);
    let count = fields.iter().map(|(i, _, _)| i + 1).max().unwrap();
    w.bits(count as u32, 8);
    for i in 0..count {
        let Some(&(_, value, width)) = fields.iter().find(|f| f.0 == i) else {
            w.bits(0, 1);
            continue;
        };
        w.bits(1, 1);
        w.bits(u32::from(value != 0), 1);
        if value == 0 {
            continue;
        }
        if width == 0 {
            w.bits(0, 1);
            w.bits(value + 4096, 13);
        } else {
            w.bits(value, width);
        }
    }
}

fn baseline_item(w: &mut Writer) {
    w.bits(72, 10);
    w.bits(0, 1); // not removed
    w.bits(0, 1); // no changes from baseline
}

fn field_value(packet: &Packet, path: &str) -> u32 {
    let range = packet.field_bits(path).unwrap();
    assert!(range.len() <= 32);
    range.rev().fold(0, |value, bit| {
        value << 1 | u32::from((packet.content.body[bit / 8] >> (bit % 8)) & 1)
    })
}

fn field_bytes<'a>(packet: &'a Packet, path: &str) -> &'a [u8] {
    let bits = packet
        .field_bits(path)
        .unwrap_or_else(|| panic!("Missing bits for {path}"));
    assert_eq!((bits.start % 8, bits.end % 8), (0, 0), "{path}");
    &packet.content.body[bits.start / 8..bits.end / 8]
}

fn assert_decoded_order(packet: &Packet, mut next: usize, paths: &[&str]) {
    for path in paths {
        let bits = packet
            .field_bits(path)
            .unwrap_or_else(|| panic!("Missing bits for {path}"));
        assert_eq!(bits.start, next, "{path}");
        next = bits.end;
    }
    assert!(packet.metadata.decompressed);
    assert_eq!(next.div_ceil(8), packet.content.body.len());
    assert!(packet.field_bits("padding_bits").is_none());
}

#[tokio::test]
async fn map_restart_and_snapshot_follow_wire_order_even_with_a_trailing_chat() -> Result<()> {
    for restart_first in [true, false] {
        let ctx = in_game();
        let packet = message(1, |w| {
            if restart_first {
                server_command(w, 1, "map_restart");
            }
            write_snapshot(w, 1, 0, 0, baseline_item);
            if !restart_first {
                server_command(w, 1, "map_restart");
            }
            server_command(w, 2, r#"chat "ready""#);
        });
        let (packet, _, ready) = decode(&ctx, packet).await?;
        let data: Value = serde_json::from_str(&packet.content.json)?;
        assert_eq!(packet.metadata.packet_name, "SVC_SNAPSHOT");
        assert_eq!(data["commands"][1]["message"], "ready");
        let order = if restart_first {
            ["commands/0", "snapshot", "commands/1", "message_end"]
        } else {
            ["snapshot", "commands/0", "commands/1", "message_end"]
        };
        // The channel sequence and reliable acknowledgement are each 32 bits.
        assert_decoded_order(&packet, 64, &order);
        let guard = ctx.read().await;
        let session = Session::get(&guard)?;
        // A restart after a valid snapshot must invalidate that same snapshot.
        assert_eq!(!session.snapshots.is_empty(), restart_first);
        assert_eq!(ready, restart_first);
        assert_eq!(session.server_command_seq, 2);
    }
    Ok(())
}

#[tokio::test]
async fn service_commands_have_distinct_offsets_in_a_shared_datagram() -> Result<()> {
    let packet = message(1, |w| {
        w.bits(Opcode::SVC_NOP.into(), 8);
        for codec in [Opcode::SVC_VOIP_OPUS, Opcode::SVC_VOIP_SPEEX] {
            w.bits(codec.into(), 8);
            w.bits(0, 16); // sender
            w.bits(1, 8); // generation
            w.bits(42, 32);
            w.bits(1, 8); // frames
            w.bits(2, 16); // bytes
            w.bits(1, 2); // flags
            w.bits(0xab, 8);
            w.bits(0xcd, 8);
        }
        w.bits(Opcode::SVC_NOP.into(), 8);
        for block in [1, 2] {
            w.bits(Opcode::SVC_DOWNLOAD.into(), 8);
            w.bits(block, 16);
            w.bits(1, 16);
            w.bits(42, 8);
        }
        w.bits(Opcode::SVC_DOWNLOAD.into(), 8); // Negative size carries an error.
        w.bits(0, 16);
        w.bits(u32::MAX, 32);
        for byte in b"missing\0" {
            w.bits((*byte).into(), 8);
        }
    });
    let (packet, _, _) = decode(&in_game(), packet).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["no_ops"], serde_json::json!(["SVC_NOP", "SVC_NOP"]));
    assert_eq!(json["voice"][0]["codec"], "OPUS");
    assert_eq!(json["voice"][1]["codec"], "SPEEX");
    assert_eq!(
        field_value(&packet, "voice/1/codec"),
        u32::from(Opcode::SVC_VOIP_SPEEX)
    );
    assert_eq!(field_value(&packet, "voice/1/flags"), 1);
    assert_eq!(field_value(&packet, "voice/1/data/0"), 0xab);
    assert_eq!(field_value(&packet, "voice/1/data/1"), 0xcd);
    assert_eq!(json["voice"][0]["data"], serde_json::json!([0xab, 0xcd]));
    assert_eq!(json["downloads"][0]["block"], 1);
    assert_eq!(json["downloads"][1]["block"], 2);
    assert_eq!(json["downloads"][2]["file_size_bytes"], -1);
    assert_eq!(json["downloads"][2]["error"], "missing");

    assert_decoded_order(
        &packet,
        0,
        &[
            "sequence",
            "reliable_ack",
            "no_ops/0",
            "voice/0/codec",
            "voice/0/client_id",
            "voice/0/generation",
            "voice/0/sequence",
            "voice/0/frames",
            "voice/0/size_bytes",
            "voice/0/flags",
            "voice/0/data/0",
            "voice/0/data/1",
            "voice/1",
            "no_ops/1",
            "downloads/0",
            "downloads/1",
            "downloads/2",
            "message_end",
        ],
    );
    Ok(())
}

#[tokio::test]
async fn pickup_snapshot_expands_the_ack_and_keeps_delta_bits() -> Result<()> {
    // Reassembled SVC_SNAPSHOT 30. Only the two relevant objects from
    // frame 29 are needed to associate the pickup with the removed item.
    let mut packet = Packet::default();
    packet.set_body(vec![
        0x1e, 0x00, 0x00, 0x00, 0x5b, 0xfd, 0xdf, 0x62, 0x21, 0x44, 0xb7, 0xfb, 0xb5, 0x5f, 0x1b,
        0x0b, 0x21, 0x2a, 0xcd, 0x31, 0x83, 0x58, 0xef, 0xf8, 0x81, 0xf3, 0xff, 0x81, 0x07, 0x28,
        0xcb, 0x50, 0x82, 0xc5, 0x3e, 0x1f, 0x82, 0x69, 0x8e, 0x7d, 0xb2, 0x02,
    ]);
    let mut s = session(false);
    s.queue("acknowledged".into())?;
    s.game = Some(Arc::new(GameState::default()));
    s.snapshots.push_back(Arc::new(world::Snapshot {
        sequence: 29,
        entities: [
            (
                1,
                Arc::new(serde_json::from_str(r#"{"entity_type":1,"client_id":1}"#)?),
            ),
            (
                110,
                Arc::new(serde_json::from_str(
                    r#"{"entity_type":2,"model_index":9,"x":-58,"y":1245}"#,
                )?),
            ),
        ]
        .into(),
        ..Default::default()
    }));
    let (packet, _, _) = decode(&Arc::new(RwLock::new(context(s))), packet).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["sequence"], 30);
    assert_eq!(json["reliable_ack"], 1);
    assert_eq!(json["snapshot"]["server_time_ms"], 1040594300);
    let player = &json["snapshot"]["entities"][0];
    assert_eq!(player["event"], "ITEM_PICKUP");
    assert_eq!(player["matched_item_id"], 110);
    assert_eq!(packet.field_bits("sequence"), Some(0..32));
    assert_eq!(&packet.content.body[..9], &[30, 0, 0, 0, 1, 0, 0, 0, 7]);
    assert_eq!(packet.field_bits("reliable_ack"), Some(32..64));
    assert_eq!(packet.field_bits("snapshot/server_time_ms"), Some(72..104));
    assert_eq!(field_value(&packet, "snapshot/server_time_ms"), 1040594300);
    assert_eq!(field_value(&packet, "snapshot/entities/0/event"), 19);
    assert_eq!(field_value(&packet, "snapshot/entities/0/event_counter"), 1);
    assert_eq!(field_value(&packet, "snapshot/entities/1/entity_id"), 110);
    assert_eq!(field_value(&packet, "snapshot/entities_end"), 1023);
    assert_eq!(field_value(&packet, "message_end"), 8);
    assert_decoded_order(
        &packet,
        0,
        &["sequence", "reliable_ack", "snapshot", "message_end"],
    );
    Ok(())
}

#[tokio::test]
async fn snapshot_384_distinguishes_the_observer_slot_from_the_packed_entity() -> Result<()> {
    // Re-encoded from a decompressed snapshot with a single player entering view.
    let mut packet = Packet::default();
    packet.set_body(vec![
        0x80, 0x01, 0x00, 0x00, 0x5b, 0xfd, 0x0f, 0xee, 0xbc, 0x2c, 0xd1, 0xed, 0x7e, 0xed, 0x2b,
        0x74, 0x5e, 0x96, 0xa8, 0x74, 0xc8, 0x0a, 0x70, 0x82, 0xe2, 0xdf, 0x89, 0x15, 0xf1, 0xfc,
        0x79, 0x0d, 0xe3, 0x1c, 0x73, 0xf7, 0x1b, 0x2c, 0x0f, 0x65, 0xcc, 0x30, 0x6d, 0x7c, 0xef,
        0xe9, 0x0c, 0xff, 0xc9, 0x37, 0x43, 0xde, 0xa3, 0x83, 0xde, 0x98, 0x15, 0xbd, 0xe7, 0x4b,
        0x4e, 0x56,
    ]);
    let mut s = session(false);
    s.queue("acknowledged".into())?;
    s.game = Some(Arc::new(GameState::default()));
    s.snapshots.push_back(Arc::new(world::Snapshot {
        sequence: 383,
        ..Default::default()
    }));
    let (packet, _, _) = decode(&Arc::new(RwLock::new(context(s))), packet).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let snapshot = &json["snapshot"];
    assert_eq!(snapshot["player"]["entity_id"], 0);
    assert!(packet.field_bits("snapshot/player/entity_id").is_none());
    assert_eq!(
        field_value(&packet, "snapshot/player/command_time_ms"),
        1046039700
    );
    assert_eq!(&packet.content.body[0x16..=0x17], &[0x04, 0x60]);
    assert_eq!(&packet.content.body[0x31..=0x32], &[0x2f, 0x5a]);
    let entity = &snapshot["entities"][0];
    assert_eq!(entity["entity_id"], 1);
    assert_eq!(entity["torso_animation"], "TORSO_STAND");
    assert_eq!(entity["torso_animation_toggle"], true);
    assert_eq!(entity["legs_animation_toggle"], false);
    for (field, bits, value) in [
        ("entity_id", 178..188, 1),
        ("x", 202..215, 4096 - 347),
        ("y", 218..231, 4096 + 1026),
        ("velocity_x", 234..266, 6.3255854_f32.to_bits()),
        ("torso_animation", 394..401, 11),
        ("torso_animation_toggle", 401..402, 1),
        ("legs_animation", 405..412, 18),
        ("legs_animation_toggle", 412..413, 0),
        ("ground_entity_id", 415..425, 1023),
        ("weapon", 439..447, 6),
        ("client_id", 449..457, 1),
        ("solid", 489..513, 4200463),
    ] {
        let path = format!("snapshot/entities/0/{field}");
        assert_eq!(packet.field_bits(&path), Some(bits), "{path}");
        assert_eq!(field_value(&packet, &path), value, "{path}");
    }
    Ok(())
}

#[tokio::test]
async fn snapshot_eof_keeps_its_width_and_excludes_compressor_padding() -> Result<()> {
    let mut packet = Packet::default();
    packet.set_body(vec![
        0x12, 0x03, 0x00, 0x00, 0x5b, 0xfd, 0x3b, 0xed, 0xa0, 0x01, 0xaf, 0xed, 0x7e, 0xed, 0x57,
        0x1d, 0x34, 0xe0, 0x65, 0xb2, 0x02,
    ]);
    let mut s = session(false);
    s.queue("acknowledged".into())?;
    s.game = Some(Arc::new(GameState::default()));
    s.snapshots.push_back(Arc::new(world::Snapshot {
        sequence: 785,
        ..Default::default()
    }));
    dispatch(&mut packet, Arc::new(RwLock::new(context(s)))).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["sequence"], 786);
    assert_eq!(json["padding_bits"], 6);
    let bits = &packet.metadata.bit_ranges;
    assert_eq!(bits["snapshot/entities_end"], 178..188);
    assert_eq!(bits["message_end"], 188..196);
    assert_eq!(packet.content.body.len(), 25);
    assert!(packet.field_bits("padding_bits").is_none());
    Ok(())
}

#[tokio::test]
async fn empty_entity_delta_does_not_claim_the_terminator_or_eof() -> Result<()> {
    // SVC_SNAPSHOT 12390 ends with a 10-bit ID sentinel and an 8-bit opcode.
    let mut packet = Packet::default();
    packet.set_body(vec![
        0x66, 0x30, 0x00, 0x00, 0x5b, 0xfd, 0xa7, 0x2f, 0x06, 0x9e, 0x91, 0xb6, 0xfb, 0xb5, 0x07,
        0x14, 0x03, 0xcf, 0x48, 0x26, 0x2b,
    ]);
    let mut s = session(false);
    s.queue("acknowledged".into())?;
    s.game = Some(Arc::new(GameState::default()));
    s.snapshots.push_back(Arc::new(world::Snapshot {
        sequence: 12389,
        ..Default::default()
    }));
    dispatch(&mut packet, Arc::new(RwLock::new(context(s)))).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let frame = &json["snapshot"];
    assert_eq!(frame["player"]["command_time_ms"], 1022473350);
    assert_eq!(frame["entities"], serde_json::json!([]));
    assert_eq!(frame["entities_end"], "ENTITYNUM_NONE (1023)");
    assert_eq!(json["message_end"], "SVC_EOF");
    assert_eq!(json["padding_bits"], 2);
    let offsets = &packet.metadata.offsets_info;
    assert!(!offsets.contains_key("snapshot/entities"));
    let end = &offsets["snapshot/entities_end"];
    assert_eq!((end.offset, end.size), (22, 2));
    let player = &offsets["snapshot/player"];
    assert_eq!(player.offset + player.size, 23);
    assert_eq!(offsets["message_end"].offset, 23);
    assert!(!offsets.contains_key("padding_bits"));
    Ok(())
}

#[test]
fn move_fields_follow_reliable_commands_with_and_without_a_channel_checksum() -> Result<()> {
    for legacy in [true, false] {
        let mut s = session(legacy);
        s.game = Some(Arc::new(GameState::default()));
        s.incoming = 7;
        s.queue("follow 2".into())?;
        s.queue("follow 3".into())?;
        for delta in [false, true] {
            if delta {
                s.snapshots.push_back(Arc::new(world::Snapshot {
                    sequence: s.incoming,
                    ..Default::default()
                }));
            }
            let packet = s.reply(false)?;
            let json: Value = serde_json::from_str(&packet.content.json)?;
            assert_eq!(json["usercmd"]["delta"], delta);
            assert_eq!(packet.field_bits("sequence"), Some(0..32));
            assert_eq!(packet.field_bits("qport"), Some(32..48));
            assert_eq!(packet.field_bits("checksum"), (!legacy).then_some(48..80));
            assert_decoded_order(
                &packet,
                if legacy { 48 } else { 80 },
                &[
                    "server_id",
                    "message_ack",
                    "command_ack",
                    "commands/0",
                    "commands/1",
                    "usercmd/delta",
                    "usercmd/count",
                    "usercmd/time_is_delta",
                    "usercmd/server_time_ms",
                    "usercmd/input_changed",
                    "message_end",
                ],
            );
            assert_eq!(packet.field_bits("usercmd/input_changed").unwrap().len(), 1);
            let start = packet.field_bits("commands/1").unwrap().end;
            let end = packet.field_bits("message_end").unwrap().start;
            assert_eq!(packet.field_bits("usercmd"), Some(start..end));
        }
    }
    Ok(())
}

#[test]
fn idle_move_separates_the_command_from_eof_and_alignment_byte() -> Result<()> {
    let mut s = session(true);
    s.game = Some(Arc::new(GameState {
        server_id: 1116318604,
        ..Default::default()
    }));
    s.incoming = 12390;
    s.server_command_seq = 6;
    s.server_time = 1022473400;
    s.snapshots.push_back(Arc::new(world::Snapshot {
        sequence: s.incoming,
        ..Default::default()
    }));
    let mut packet = s.reply(false)?;
    let outgoing = packet.take_for_send();
    assert!(packet.content.encoded_body.is_none());
    let ctx = context(s.clone());
    let wire = PacketSerializer.serialize(&outgoing, &ctx)?;
    assert_eq!(wire.len(), packet.metadata.packet_size);
    assert!(PacketSerializer.serialize(&packet, &ctx).is_err());
    let json: Value = serde_json::from_str(&packet.content.json)?;
    assert_eq!(json["usercmd"]["count"], 1);
    assert_eq!(json["message_end"], "CLC_EOF");
    assert_eq!(json["padding_bits"], 8);
    assert_eq!(packet.metadata.packet_size, 23);
    assert_eq!(packet.content.body.len(), 26);
    assert_eq!(packet.field_bits("usercmd"), Some(144..194));
    assert_eq!(packet.field_bits("usercmd/time_is_delta"), Some(160..161));
    assert_eq!(packet.field_bits("usercmd/server_time_ms"), Some(161..193));
    assert_eq!(
        field_value(&packet, "usercmd/server_time_ms"),
        s.server_time
    );
    assert_eq!(packet.field_bits("message_end"), Some(194..202));
    assert_eq!(field_value(&packet, "message_end"), 5);
    assert!(packet.field_bits("padding_bits").is_none());
    // The mask and extra alignment byte belong exclusively to the datagram.
    let mut payload = wire[6..].to_vec();
    let seed = s.challenge ^ s.game.as_ref().unwrap().server_id ^ s.incoming;
    network::apply_mask(&mut payload, 12, seed, &s.server_command);
    assert_eq!(&payload[15..], &[0x11, 0x00]);
    Ok(())
}

#[tokio::test]
async fn lost_delta_does_not_invent_an_object_or_replace_the_last_good_snapshot() -> Result<()> {
    let ctx = in_game();
    let objects = world::source();
    let (inactive, _, ready) = decode(&ctx, snapshot(1, 0, 2, baseline_item)).await?;
    assert!(!ready);
    assert_eq!(inactive.field_bits("snapshot/active").unwrap().len(), 1);
    assert_eq!(field_value(&inactive, "snapshot/active"), 1);
    assert!((objects.list)(&*ctx.read().await).is_empty());
    let (_, reply, ready) = handle(&ctx, snapshot(2, 0, 0, baseline_item)).await?;
    assert!(ready);
    assert_eq!(reply.metadata.packet_name, "CLC_MOVE");
    let item = (objects.inspect)(&*ctx.read().await, 72).unwrap();
    assert_eq!(item["name"], "Rocket Launcher");
    assert_eq!(item["x"], 20.);
    let (frame, reply, ready) = handle(&ctx, snapshot(4, 1, 0, baseline_item)).await?;
    assert!(!ready);
    assert_eq!(frame["snapshot"]["missing_base"], true);
    assert!(frame["snapshot"]["entities"][0].get("change").is_none());
    assert_eq!(reply.metadata.packet_name, "CLC_MOVE_NO_DELTA");
    assert_eq!((objects.inspect)(&*ctx.read().await, 72), Some(item));
    handle(&ctx, snapshot(5, 0, 0, |_| {})).await?;
    assert!((objects.inspect)(&*ctx.read().await, 72).is_none());
    handle(&ctx, snapshot(6, 1, 0, baseline_item)).await?;
    assert!((objects.inspect)(&*ctx.read().await, 72).is_some());
    Ok(())
}

#[tokio::test]
async fn history_uses_message_sequence_and_shares_unchanged_entities() -> Result<()> {
    let ctx = in_game();
    handle(&ctx, snapshot(1, 0, 0, baseline_item)).await?;
    handle(
        &ctx,
        message(2, |w| server_command(w, 1, r#"cs 544 "n\Angel\t\0""#)),
    )
    .await?;
    handle(&ctx, snapshot(3, 2, 0, |_| {})).await?;
    for seq in 4..100 {
        handle(&ctx, snapshot(seq, 1, 0, |_| {})).await?;
    }
    let guard = ctx.read().await;
    let frames = &Session::get(&guard)?.snapshots;
    assert_eq!(frames.len(), 32);
    assert_eq!(frames.back().unwrap().sequence, 99);
    assert!(Arc::ptr_eq(
        &frames.front().unwrap().entities[&72],
        &frames.back().unwrap().entities[&72]
    ));
    Ok(())
}

#[tokio::test]
async fn a_playing_team_assignment_drops_the_session_without_input() -> Result<()> {
    let ctx = in_game();
    let mut packet = message(1, |w| server_command(w, 1, r#"cs 545 "n\Observer\t\1""#));
    let outputs = dispatch(&mut packet, ctx).await?;
    assert!(
        outputs
            .iter()
            .all(|o| !matches!(o, HandlerOutput::Packets(_)))
    );
    assert!(outputs.iter().any(|o| matches!(
        o, HandlerOutput::Requests(requests)
        if matches!(requests.last(), Some(Request::Drop(super::PLUGIN_LABEL)))
    )));
    Ok(())
}

#[test]
fn reliable_commands_are_retried_until_acknowledged_and_keep_their_mask_key() -> Result<()> {
    let mut s = session(true);
    s.queue("cp 17".into())?;
    for _ in 0..2 {
        let sent = s.reply(false)?;
        let json: Value = serde_json::from_str(&sent.content.json)?;
        assert_eq!(json["commands"][0]["sequence"], 1);
        assert_eq!(json["commands"][0]["text"], "cp 17");
    }
    s.client_ack = 1;
    let sent = s.reply(false)?;
    let json: Value = serde_json::from_str(&sent.content.json)?;
    assert!(json.get("commands").is_none());
    assert_eq!(s.acknowledged(1)?, "cp 17");
    assert!(s.acknowledged(2).is_err());
    for _ in 0..64 {
        s.queue("next".into())?;
    }
    assert!(s.acknowledged(1).is_err());
    assert!(s.queue("overflow".into()).is_err());
    Ok(())
}

#[tokio::test]
async fn corpse_keeps_its_own_id_and_the_original_player_slot() -> Result<()> {
    let ctx = in_game();
    handle(
        &ctx,
        message(1, |w| server_command(w, 1, r#"cs 544 "n\Angel\t\0""#)),
    )
    .await?;
    let packet = snapshot(2, 0, 0, |w| {
        entity_delta(w, 64, &[(11, 1, 8), (17, 1, 19)]);
    });
    let (json, _, _) = handle(&ctx, packet).await?;
    let row = &json["snapshot"]["entities"][0];
    assert_eq!(row["client_id"], 0);
    assert_eq!(row["entity_id"], 64);
    let source = world::source();
    assert!(source.mentions(row, 0));
    let body = (source.inspect)(&*ctx.read().await, 64).unwrap();
    assert_eq!(body["name"], "Angel");
    assert_eq!(body["object_type"], "Corpse");
    assert_eq!(body["dead"], true);
    Ok(())
}

#[cfg(feature = "tui")]
#[tokio::test]
async fn packet_objects_keep_their_state_when_the_receiver_falls_behind() -> Result<()> {
    use crate::client::{HandlerOutput, OrderedOutput};

    let ctx = in_game();
    let (packet, _, _) = decode(
        &ctx,
        snapshot(1, 0, 0, |w| {
            entity_delta(w, 64, &[(11, 1, 8), (17, 1, 19)]);
        }),
    )
    .await?;
    let output = OrderedOutput::new(
        super::PLUGIN_LABEL,
        Arc::new(vec![HandlerOutput::Packets(vec![packet])]),
    )
    .capture_objects(&ctx)
    .await;
    ctx.write().await.remove::<Session>();
    let objects = output.objects.unwrap();
    let (row, fields) = objects[0]
        .states
        .iter()
        .find(|(row, _)| row.id == 64)
        .unwrap();
    assert_eq!(row.kind, "Corpse");
    let state: Value = serde_json::from_slice(fields)?;
    assert_eq!(state["entity_id"], 64);
    assert_eq!(state["dead"], true);
    Ok(())
}

#[tokio::test]
async fn obituary_resolves_the_implicit_killer_and_only_links_transmitted_fields() -> Result<()> {
    let ctx = in_game();
    let profiles = message(1, |w| {
        server_command(w, 1, r#"cs 544 "n\^3Angelyss\t\0""#);
        server_command(w, 2, r#"cs 546 "n\Dark\t\0""#);
    });
    handle(&ctx, profiles).await?;
    let mut packet = snapshot(2, 0, 0, |w| {
        // ET_EVENTS + EV_OBITUARY, MOD_ROCKET_SPLASH, victim slot 2.
        entity_delta(w, 82, &[(11, 73, 8), (13, 7, 8), (18, 2, 10)]);
    });
    dispatch(&mut packet, ctx).await?;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let row = &json["snapshot"]["entities"][0];
    assert_eq!(row["name"], "OBITUARY");
    assert_eq!(row["victim_name"], "Dark");
    assert_eq!(row["killer_name"], "Angelyss");
    assert_eq!(row["means_of_death"], "ROCKET_SPLASH");
    let result = super::activity::collect(&packet);
    let death = &result.events[0];
    assert_eq!(death.kind, "OBITUARY");
    assert_eq!(death.text, "Angelyss killed Dark · ROCKET_SPLASH");
    assert_eq!(death.objects, [82, 2, 0]);
    assert_eq!(death.path, "snapshot/entities/0/entity_type");
    let victim_only = death.fallback.as_deref().unwrap();
    assert_eq!(victim_only.text, "Dark died · ROCKET_SPLASH");
    assert_eq!(victim_only.objects, [82, 2]);
    assert_eq!(victim_only.path, death.path);
    assert!(world::source().mentions(row, 0));
    let ranges = &packet.metadata.offsets_info;
    assert!(!ranges.contains_key("snapshot/entities/0/killer_id"));
    assert_eq!(
        ranges["snapshot/entities/0/victim_id"].offset,
        ranges["snapshot/entities/0/other_entity_id"].offset
    );
    Ok(())
}

#[tokio::test]
async fn player_array_slots_select_only_their_own_values() -> Result<()> {
    let groups = [
        ("stats", 16),
        ("persistent", 16),
        ("ammo", 16),
        ("powerup_until_ms", 32),
    ];
    let frame = message(1, |w| {
        w.bits(7, 8);
        w.bits(42, 32);
        w.bits(0, 32); // no base, flags, area mask or scalar fields
        w.bits(1, 1);
        for (group, (_, width)) in groups.iter().enumerate() {
            w.bits(1, 1);
            w.bits(0xffff, 16);
            for index in 0..16 {
                w.bits((group * 16 + index + 1) as u32, *width);
            }
        }
        w.bits(1023, 10);
    });
    let (packet, _, _) = decode(&in_game(), frame).await?;
    for (group, (name, width)) in groups.into_iter().enumerate() {
        for index in 0..16 {
            let key = super::labels::stat(name, index, false);
            let path = format!("snapshot/player/{name}/{key}");
            assert_eq!(packet.field_bits(&path).unwrap().len(), width, "{path}");
            assert_eq!(
                field_value(&packet, &path),
                (group * 16 + index + 1) as u32,
                "{path}"
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn player_arrays_patch_changed_slots_and_keep_signed_values() -> Result<()> {
    let ctx = in_game();
    for (seq, mask, health) in [(1, 17, 100), (2, 1, -5)] {
        let frame = message(seq, |w| {
            w.bits(7, 8);
            w.bits(42, 32);
            w.bits(seq - 1, 8);
            w.bits(0, 8);
            w.bits(0, 8);
            w.bits(0, 8);
            w.bits(1, 1);
            w.bits(1, 1);
            w.bits(mask, 16);
            w.bits(health as u32, 16);
            if mask == 17 {
                w.bits(25, 16);
            }
            w.bits(0, 3);
            w.bits(1023, 10);
        });
        handle(&ctx, frame).await?;
        let me = (world::source().inspect)(&*ctx.read().await, 1).unwrap();
        assert_eq!(me["stats"]["health"], health);
        assert_eq!(me["stats"]["armor"], 25);
    }
    Ok(())
}

#[tokio::test]
async fn repeated_server_commands_do_not_reset_the_map_or_replay_partial_profiles() -> Result<()> {
    let ctx = in_game();
    handle(&ctx, snapshot(1, 0, 0, baseline_item)).await?;
    let frame = message(2, |w| {
        server_command(w, 1, r#"bcs0 544 "n\Blue ""#);
        server_command(w, 2, r#"bcs1 544 "An""#);
        server_command(w, 2, r#"bcs1 544 "An""#);
        server_command(w, 3, r#"bcs2 544 "gel\t\0""#);
    });
    let (data, _, _) = handle(&ctx, frame).await?;
    assert_eq!(data["commands"][2]["repeated"], true);
    assert_eq!(data["commands"][3]["config"]["name"], "Blue Angel");
    handle(&ctx, message(3, |w| server_command(w, 3, "map_restart"))).await?;
    assert!(!(world::source().list)(&*ctx.read().await).is_empty());
    handle(&ctx, message(4, |w| server_command(w, 4, "map_restart"))).await?;
    assert!((world::source().list)(&*ctx.read().await).is_empty());
    Ok(())
}

#[tokio::test]
async fn corrupt_messages_do_not_commit_partial_state() -> Result<()> {
    let ctx = in_game();
    for size in 0..=4 {
        let mut packet = Packet::default();
        packet.set_body(vec![0; size]);
        assert!(dispatch(&mut packet, ctx.clone()).await.is_err());
    }
    for mut packet in [
        // These opcodes only make sense inside the gamestate's nested stream.
        message(1, |w| w.bits(Opcode::SVC_BASELINE.into(), 8)),
        message(1, |w| w.bits(Opcode::SVC_CONFIGSTRING.into(), 8)),
        message(1, |w| {
            // A second snapshot would reuse the first one's sequence and offsets.
            write_snapshot(w, 1, 0, 0, baseline_item);
            write_snapshot(w, 1, 0, 0, baseline_item);
        }),
        message(1, |w| {
            server_command(w, 1, "map_restart");
            w.bits(99, 8)
        }),
        snapshot(1, 0, 0, |w| {
            baseline_item(w);
            baseline_item(w)
        }),
        snapshot(1, 0, 0, |w| {
            w.bits(10, 10);
            w.bits(0, 1);
            w.bits(1, 1);
            w.bits(52, 8)
        }),
    ] {
        assert!(dispatch(&mut packet, ctx.clone()).await.is_err());
    }
    let guard = ctx.read().await;
    let session = Session::get(&guard)?;
    assert_eq!(session.incoming, 0);
    assert_eq!(session.server_command_seq, 0);
    assert!(session.snapshots.is_empty());
    Ok(())
}
