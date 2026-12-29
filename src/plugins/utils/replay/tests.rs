use super::*;
use crate::plugins::utils::session::ten::Record;
#[cfg(any(feature = "wow-wotlk", feature = "uo"))]
use crate::plugins::utils::session::ten::Writer;
#[cfg(any(feature = "wow-wotlk", feature = "uo"))]
use std::fs::File;

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn activity_world_log_inspects_client_requests_without_replaying_actions() -> Result<()> {
    use crate::plugins::games::wow::wotlk::realm::Processors;

    let file = tempfile::NamedTempFile::new()?;
    std::fs::write(
        file.path(),
        concat!(
            "2026-01-01 00:00:00.100\nCLIENT:\nOPCODE: CMSG_USE_ITEM (0x00AB)\nDATA:\n",
            "FF 07 01 2A000000 2100000000000040 00000000 00 02000000 0107\n\n",
            "2026-01-01 00:00:00.200\nCLIENT:\nOPCODE: CMSG_USE_ITEM (0x00AB)\nDATA:\nFF 07\n\n",
            "2026-01-01 00:00:00.300\nSERVER:\nOPCODE: SMSG_ATTACKSTART (0x0143)\nDATA:\n",
            "2A00000000000000 0700000000000000\n\n",
        ),
    )?;
    let (tx, mut rx) = async_broadcast::broadcast(10);
    play(
        Input {
            path: Some(file.path().into()),
            realtime: Some(false),
        },
        tx,
        SharedContext::default(),
    )
    .await?;
    let source = Processors.activity_source().unwrap();
    let mut packets = vec![];
    let mut errors = 0;
    while let Ok(out) = rx.try_recv() {
        for output in out.outputs.iter() {
            match output {
                HandlerOutput::Packets(batch) => packets.extend_from_slice(batch),
                HandlerOutput::Messages(ms) => {
                    errors += ms.iter().filter(|m| m.msg_type == MsgType::Error).count();
                }
                HandlerOutput::Connected => {}
                _ => panic!("Unexpected output from an offline log"),
            }
        }
    }
    assert_eq!(packets.len(), 3);
    assert_eq!(packets[0].metadata.packet_type, PacketType::Outgoing);
    let request = &source(&packets[0]).events[0];
    assert_eq!(request.kind, "USE_REQUEST");
    assert_eq!(request.objects, [0x4000_0000_0000_0021, 7]);
    assert_eq!(packets[0].field_bits(&request.path), Some(56..120));
    assert_eq!(errors, 1);
    assert!(source(&packets[1]).events.is_empty());
    assert_eq!(packets[1].content.body, [255, 7]);
    assert_eq!(source(&packets[2]).events[0].kind, "ATTACK_START");
    Ok(())
}

#[cfg(feature = "uo")]
#[tokio::test]
async fn activity_ten_annotates_uo_clicks_at_their_position_in_the_stream() -> Result<()> {
    use crate::plugins::games::uo::{game::Processors, opcodes::Opcode, protocol};

    let file = tempfile::NamedTempFile::new()?;
    let mut writer = Writer::new(file.reopen()?, 0)?;
    let row = Record {
        elapsed_ms: 0,
        stream: 0,
        tag: session::BEGIN,
        data: b"uo-game\0\x07\0\x64\0",
    };
    writer.push(row)?;
    let cfg = toml::from_str(include_str!("../../games/uo/connection.toml"))?;
    let click = protocol::decode(&[6, 0, 0, 0, 42], PacketType::Outgoing, &cfg)?;
    let mut name = Vec::from(b"\0\0\0\x2aAlder");
    name.resize(34, 0);
    for (opcode, body) in [
        (Opcode::MOBILE_NAME, name),
        (Opcode::REMOVE_OBJECT, 42u32.to_be_bytes().to_vec()),
    ] {
        let mut packet = Packet::default();
        packet.set_opcode(opcode.into());
        packet.set_body(body);
        writer.push(Record {
            tag: session::INCOMING,
            data: &session::incoming(&packet)?.0,
            ..row
        })?;
        writer.push(Record {
            tag: session::OUTGOING,
            data: &session::outgoing(&click)?,
            ..row
        })?;
    }
    writer.push(Record {
        tag: session::END,
        data: &[],
        ..row
    })?;
    writer.finish()?;

    let (tx, mut rx) = async_broadcast::broadcast(16);
    play(
        Input {
            path: Some(file.path().into()),
            realtime: Some(false),
        },
        tx,
        SharedContext::default(),
    )
    .await?;
    let source = Processors.activity_source().unwrap();
    let mut names = vec![];
    while let Ok(out) = rx.try_recv() {
        for output in out.outputs.iter() {
            if let HandlerOutput::Packets(batch) = output {
                for packet in batch
                    .iter()
                    .filter(|p| p.metadata.packet_type == PacketType::Outgoing)
                {
                    let event = &source(packet).events[0];
                    assert_eq!(event.kind, "INTERACT");
                    assert_eq!(packet.field_bits(&event.path), Some(0..32));
                    assert_eq!(packet.content.body, click.content.body);
                    names.push(event.text.clone());
                }
            }
        }
    }
    assert_eq!(names, ["Alder", "Mobile 0x0000002A"]);
    Ok(())
}

#[tokio::test]
async fn replay_rejects_an_unavailable_game_or_orphan_frame() {
    let (tx, _rx) = async_broadcast::broadcast(10);
    let mut player = Player::new(false, tx, SharedContext::default());
    assert!(player.begin(1, "unknown", &[]).await.is_err());
    let row = Record {
        elapsed_ms: 0,
        tag: session::END,
        stream: 1,
        data: &[],
    };
    assert!(player.record(0, row).await.is_err());
    assert!(
        player
            .record(
                0,
                Record {
                    tag: session::BEGIN,
                    ..row
                }
            )
            .await
            .is_err()
    );
}

#[tokio::test]
async fn replay_preserves_accurate_delays_and_equal_timestamps() -> Result<()> {
    let (tx, _rx) = async_broadcast::broadcast(10);
    let mut player = Player::new(true, tx, SharedContext::default());
    let start = Instant::now();
    for ms in [8200, 8200, 8201, 8222] {
        player.wait_until(ms).await?;
    }
    assert!(start.elapsed() >= Duration::from_millis(22));
    assert_eq!(player.timestamp, 8222);
    Ok(())
}

#[cfg(any(feature = "wow-wotlk", feature = "uo"))]
#[tokio::test]
async fn replay_reprocesses_frames_and_never_resends_replies() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input.ten");
    let mut writer = Writer::new(File::create(&path)?, 1_700_000_000_123)?;
    let mut sessions = Vec::new();
    #[cfg(feature = "wow-wotlk")]
    {
        use crate::plugins::games::wow::wotlk::opcodes::Opcode;
        let mut p = Packet::default();
        p.set_opcode(Opcode::SMSG_LOGIN_VERIFY_WORLD.into());
        p.set_packet_name("SMSG_LOGIN_VERIFY_WORLD".into());
        p.set_body(vec![0; 20]);
        sessions.push((b"world\0".as_slice(), p, "map_id"));
    }
    #[cfg(feature = "uo")]
    {
        use crate::plugins::games::uo::opcodes::Opcode;
        let mut p = Packet::default();
        p.set_opcode(Opcode::LOGIN_CONFIRM.into());
        p.set_packet_name("LOGIN_CONFIRM".into());
        let mut body = vec![0; 36];
        body[3] = 13;
        p.set_body(body);
        sessions.push((b"uo-game\0\x07\0\x64\0".as_slice(), p, "serial"));
    }
    for (id, (data, p, _)) in sessions.iter().enumerate() {
        let row = Record {
            elapsed_ms: 1,
            stream: id as u16,
            tag: session::BEGIN,
            data,
        };
        writer.push(row)?;
        writer.push(Record {
            tag: session::INCOMING,
            data: &session::incoming(p)?.0,
            ..row
        })?;
        let mut sent = Packet::default();
        sent.set_type(PacketType::Outgoing);
        sent.set_packet_name("TEST_REPLY".into());
        writer.push(Record {
            tag: session::OUTGOING,
            data: &session::outgoing(&sent)?,
            ..row
        })?;
    }
    for id in 0..sessions.len() {
        writer.push(Record {
            elapsed_ms: 33,
            stream: id as u16,
            tag: session::END,
            data: &[],
        })?;
    }
    writer.finish()?;
    let (tx, mut rx) = async_broadcast::broadcast(100);
    play(
        Input {
            path: Some(path),
            realtime: Some(false),
        },
        tx,
        SharedContext::default(),
    )
    .await?;
    let mut packets = Vec::new();
    while let Ok(out) = rx.try_recv() {
        for event in out.outputs.iter() {
            match event {
                HandlerOutput::Packets(batch) => {
                    assert_eq!(out.timestamp_ms, 1_700_000_000_124);
                    packets.extend_from_slice(batch);
                }
                HandlerOutput::Disconnected { .. } => {
                    assert_eq!(out.timestamp_ms, 1_700_000_000_156)
                }
                HandlerOutput::Messages(ms) => {
                    assert!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                }
                _ => {}
            }
        }
    }
    assert_eq!(packets.len(), sessions.len() * 2);
    for (pair, (_, _, field)) in packets.chunks_exact(2).zip(sessions) {
        assert!(
            pair[0].content.json.contains(field),
            "{}",
            pair[0].content.json
        );
        assert!(pair[0].metadata.offsets_info.contains_key(field));
        assert_eq!(pair[1].metadata.packet_name, "TEST_REPLY");
    }
    Ok(())
}

/// Optional measurement against an operator-supplied log. Never log the path,
/// socket, timestamps or payloads. The compressed session stays in memory.
#[cfg(feature = "wow-wotlk")]
#[tokio::test]
#[ignore = "set TENTACLI_TEST_WORLD_LOG to a local World.log"]
async fn replay_world_log_round_trip() -> Result<()> {
    let path = std::env::var("TENTACLI_TEST_WORLD_LOG")?;
    let size = std::fs::metadata(&path)?.len();
    let mut input = parser::WorldLogReader::open(&path, &[], false)?;
    let mut writer = Writer::new(Vec::new(), 0)?;
    let mut count = 0u64;
    let mut skipped = 0u64;
    let mut plain = 0;
    let profile = crate::plugins::games::wow::wotlk::realm::RealmPlugin
        .session_profile()
        .unwrap();
    let mut first = None;
    let mut last = 0;
    writer.push(Record {
        elapsed_ms: 0,
        tag: session::BEGIN,
        stream: 0,
        data: b"world\0",
    })?;
    while let Some(row) = input.next_packet()? {
        let t = row.timestamp_ms.context("Invalid timestamp")?;
        ensure!(!row.outgoing, "Benchmark expects server traffic");
        let packet = row.into_packet();
        if !(profile.allowed)(&packet) {
            skipped += 1;
            continue;
        }
        let base = *first.get_or_insert(t);
        last = last.max(u64::try_from(t - base)?);
        plain += packet.content.body.len();
        let data = session::incoming(&packet)?.0;
        writer.push(Record {
            elapsed_ms: last,
            tag: session::INCOMING,
            stream: 0,
            data: &data,
        })?;
        count += 1;
    }
    writer.push(Record {
        elapsed_ms: last,
        tag: session::END,
        stream: 0,
        data: &[],
    })?;
    let bytes = writer.finish()?;
    let mut reader = session::ten::Reader::open(std::io::Cursor::new(&bytes))?;
    let mut verify = parser::WorldLogReader::open(&path, &[], false)?;
    let mut checked = 0;
    let (tx, mut rx) = async_broadcast::broadcast(128);
    let mut player = Player::new(false, tx, SharedContext::default());
    let mut processed = 0;
    for i in 0..reader.index().len() {
        for row in reader.read_block(i)?.records() {
            player.record(i64::try_from(row.elapsed_ms)?, row).await?;
            while let Ok(out) = rx.try_recv() {
                for event in out.outputs.iter() {
                    match event {
                        HandlerOutput::Packets(batch) => processed += batch.len(),
                        HandlerOutput::Messages(ms) => ensure!(
                            !ms.iter().any(|m| m.msg_type == MsgType::Error),
                            "Processing error at packet {checked}"
                        ),
                        _ => {}
                    }
                }
            }
            if row.tag != session::INCOMING {
                continue;
            }
            let packet = session::decode_incoming(row.data)?;
            loop {
                let item = verify.next_packet()?.context("Extra TEN packet")?;
                let mut other = Packet::default();
                other.set_opcode(item.opcode.into());
                if !(profile.allowed)(&other) {
                    continue;
                }
                ensure!(
                    item.opcode == u16::try_from(&packet.metadata.opcode)?
                        && item.payload == packet.content.body,
                    "Unexpected packet at {checked}"
                );
                ensure!(
                    row.elapsed_ms == u64::try_from(item.timestamp_ms.unwrap() - first.unwrap())?,
                    "Timestamp mismatch at {checked}"
                );
                checked += 1;
                break;
            }
        }
    }
    ensure!(
        count > 0 && count == checked && processed as u64 == count,
        "Incomplete round trip"
    );
    println!(
        "measured packets={count} skipped={skipped} duration_ms={last} blocks={} log_bytes={size} body_bytes={plain} ten_bytes={} ratio={:.2}x",
        reader.index().len(),
        bytes.len(),
        size as f64 / bytes.len() as f64
    );
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn replay_world_log_rejects_empty_or_unrecognized_input() -> Result<()> {
    let file = tempfile::NamedTempFile::new()?;
    for bytes in [b"".as_slice(), b"not a World.log"] {
        std::fs::write(file.path(), bytes)?;
        let (tx, _rx) = async_broadcast::broadcast(2);
        let input = Input {
            path: Some(file.path().into()),
            realtime: Some(false),
        };
        let error = play(input, tx, SharedContext::default()).await.unwrap_err();
        assert!(error.to_string().contains("No matching packets"));
    }
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[test]
fn replay_world_log_handles_fractional_times_dedup_and_both_directions() -> Result<()> {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new()?;
    for (time, source, body) in [
        ("00.100", "SERVER", "01"),
        ("00.350", "SERVER", "01"),
        ("00.850", "CLIENT", "01"),
        ("01", "SERVER", "01"),
        ("02", "SERVER", "zz"),
        ("03", "SERVER", "03"),
    ] {
        write!(
            file,
            "2026-01-01 00:00:{time}\r\n{source}:\r\nOPCODE: TEST (0x1234)\r\nDATA:\r\n{body}\r\n\r\n"
        )?;
    }
    let path = file.path().to_str().unwrap();
    let mut reader = parser::WorldLogReader::open(path, &["TEST".into()], true)?;
    let first = reader.next_packet()?.unwrap();
    let client = reader.next_packet()?.unwrap();
    assert_eq!(
        client.timestamp_ms.unwrap() - first.timestamp_ms.unwrap(),
        750
    );
    assert_eq!(
        first.into_packet().metadata.packet_type,
        PacketType::Incoming
    );
    let packet = client.into_packet();
    assert_eq!(packet.metadata.packet_type, PacketType::Outgoing);
    assert!(matches!(packet.metadata.opcode, PacketOpcode::U32(0x1234)));
    assert_eq!(reader.next_packet()?.unwrap().payload, [1]);
    assert_eq!(reader.next_packet()?.unwrap().payload, [3]);
    assert!(reader.next_packet()?.is_none());
    assert!(
        parser::WorldLogReader::open(path, &["SKIP".into()], false)?
            .next_packet()?
            .is_none()
    );
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[test]
fn replay_world_log_uses_explicit_sender_before_opcode_prefix() -> Result<()> {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new()?;
    for source in ["SERVER:\n", "CLIENT:\n", ""] {
        write!(
            file,
            "2026-01-01 00:00:00\n{source}OPCODE: CMSG_MOVE_SET_FLY (0x0346)\nDATA:\n01\n\n"
        )?;
    }
    let mut reader = parser::WorldLogReader::open(file.path().to_str().unwrap(), &[], false)?;
    for outgoing in [false, true, true] {
        assert_eq!(reader.next_packet()?.unwrap().outgoing, outgoing);
    }
    Ok(())
}

#[cfg(feature = "wow-wotlk")]
#[tokio::test]
async fn replay_world_log_accepts_expanded_and_zlib_object_updates() -> Result<()> {
    use crate::plugins::games::wow::wotlk::opcodes::Opcode;
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;
    // One OutOfRangeObjects block with no GUIDs.
    let body = [1, 0, 0, 0, 4, 0, 0, 0, 0];
    let mut zlib = ZlibEncoder::new(
        (body.len() as u32).to_le_bytes().to_vec(),
        Compression::fast(),
    );
    zlib.write_all(&body)?;
    let (tx, mut rx) = async_broadcast::broadcast(10);
    let mut player = Player::new(false, tx, SharedContext::default());
    for payload in [body.to_vec(), zlib.finish()?] {
        player
            .legacy(parser::LogPacket {
                opcode: Opcode::SMSG_COMPRESSED_UPDATE_OBJECT,
                timestamp_ms: Some(1234),
                outgoing: false,
                payload,
            })
            .await?;
    }
    let mut checked = 0;
    while let Ok(out) = rx.try_recv() {
        for event in out.outputs.iter() {
            if let HandlerOutput::Packets(packets) = event {
                for p in packets {
                    assert!(p.metadata.decompressed);
                    assert_eq!(p.content.body, body);
                    assert!(p.content.json.contains("OutOfRangeObjects"));
                    assert_eq!(p.metadata.offsets_info["blocks_amount"].offset, 0);
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 2);
    Ok(())
}
