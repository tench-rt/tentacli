use super::*;
use crate::client::{
    BytesRead, NetworkPlugin, OutgoingPolicy, PacketOpcode, PacketType, Protocol, Serializer,
};
use crate::plugins::utils::session::ten::Reader;
use std::fs::File;

const LABEL: &str = "session-test";

#[derive(Default)]
struct TestNetwork;

impl NetworkPlugin for TestNetwork {
    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            start_at: "WORLD",
            allowed: |p| p.metadata.packet_name != "LOGIN",
            ..Default::default()
        })
    }

    fn label(&self) -> ServerLabel {
        LABEL
    }

    fn protocol(&self) -> Protocol {
        Protocol::TCP
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        unreachable!("Recording must not open a connection")
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        unreachable!("Recording must not serialize network traffic")
    }
}

crate::register_plugin!(OutgoingPolicy<TestNetwork, false>, dyn NetworkPlugin);

fn packet(name: &str) -> Packet {
    let mut packet = Packet::default();
    packet.set_opcode(PacketOpcode::U16(77));
    packet.set_packet_name(name.into());
    packet.set_packet_size(7);
    packet.set_body(vec![1, 2, 3]);
    packet
}

async fn capture(recorder: &Arc<Recorder>, ctx: &SharedContext) {
    ctx.write().await.insert(recorder.clone());
    let mut input = Capture::new(&*ctx.read().await, LABEL).unwrap();
    for name in ["LOGIN", "INTRO", "WORLD", "NEXT", "LOGIN"] {
        let mut p = packet(name);
        input.prepare(&p, ctx).await;
        p.set_json("processed".into());
        p.set_body(vec![0; 7]);
        input.commit(&p);
    }
    let mut p = packet("MOVE");
    p.set_type(PacketType::Outgoing);
    p.set_encoded_body(b"private".to_vec());
    recorder.outgoing(LABEL, &p);
    recorder.disconnect(LABEL);
    recorder.outgoing(LABEL, &p);
}

#[tokio::test]
async fn recording_filters_final_opcode_names_in_both_directions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("filtered.ten");
    let (mut recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone())))).unwrap();
    let stream = Arc::get_mut(&mut recorder)
        .unwrap()
        .streams
        .get_mut(LABEL)
        .unwrap();
    stream.filter.start_at = Some("START".into());
    stream.filter.exclude = vec!["SKIP".into()];
    let ctx = SharedContext::default();
    ctx.write().await.insert(recorder.clone());
    let mut input = Capture::new(&*ctx.read().await, LABEL).unwrap();
    for name in ["WORLD", "START", "SKIP", "NEXT"] {
        // OpenArena resolves the name only after the processor decodes the datagram.
        let mut p = packet("UNKNOWN");
        input.prepare(&p, &ctx).await;
        p.set_packet_name(name.into());
        input.commit(&p);
        p.set_type(PacketType::Outgoing);
        recorder.outgoing(LABEL, &p);
    }
    recorder.finish(worker).await.unwrap();
    let mut file = Reader::open(File::open(path).unwrap()).unwrap();
    let block = file.read_block(0).unwrap();
    let names = block
        .records()
        .filter_map(|row| match row.tag {
            session::INCOMING => Some(
                session::decode_incoming(row.data)
                    .unwrap()
                    .metadata
                    .packet_name,
            ),
            session::OUTGOING => Some(
                session::decode_outgoing(row.data)
                    .unwrap()
                    .metadata
                    .packet_name,
            ),
            _ => None,
        })
        .collect::<Vec<_>>();
    // The recorded incoming bytes retain their original pre-processor name.
    assert_eq!(names, ["UNKNOWN", "START", "UNKNOWN", "NEXT"]);
}

#[tokio::test]
async fn recording_survives_reconnect_and_save_while_running() {
    let dir = tempfile::tempdir().unwrap();
    let live = dir.path().join("live.ten");
    let file = dir.path().join("capture.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(live.clone())))).unwrap();
    let ctx = SharedContext::default();
    capture(&recorder, &ctx).await;
    recorder.save(file.clone()).await.unwrap();
    capture(&recorder, &ctx).await;
    assert!(recorder.save(file.clone()).await.is_err());
    recorder.finish(worker).await.unwrap();
    for (path, count) in [(file, 1), (live, 2)] {
        let mut reader = Reader::open(File::open(path).unwrap()).unwrap();
        assert!(!reader.recovered());
        assert_eq!(reader.index().len(), count);
        let block = reader.read_block(0).unwrap();
        let data = block.records().collect::<Vec<_>>();
        assert_eq!(
            data.iter().map(|r| r.tag).collect::<Vec<_>>(),
            [
                session::BEGIN,
                session::INCOMING,
                session::INCOMING,
                session::OUTGOING,
                session::END
            ]
        );
        assert!(data.windows(2).all(|p| p[0].elapsed_ms <= p[1].elapsed_ms));
        let p = session::decode_incoming(data[1].data).unwrap();
        assert_eq!(p.metadata.packet_name, "WORLD");
        assert_eq!(p.content.body, [1, 2, 3]);
        assert!(p.content.json.is_empty());
        let reply = session::decode_outgoing(data[3].data).unwrap();
        assert_eq!(reply.content.body, [1, 2, 3]);
        assert!(reply.content.encoded_body.is_none());
    }
}

#[tokio::test]
async fn recording_temporary_and_memory_only_leave_no_files() {
    for mode in [Mode::Temporary, Mode::Memory] {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            mode,
            directory: dir.path().into(),
            ..Default::default()
        };
        let (recorder, worker) = Recorder::start(settings, None).unwrap();
        assert!(recorder.path.is_none());
        let ctx = SharedContext::default();
        capture(&recorder, &ctx).await;
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        let dest = dir.path().join("saved.ten");
        recorder.save(dest.clone()).await.unwrap();
        recorder.finish(worker).await.unwrap();
        assert_eq!(recorder.summary().packets, 3);
        assert!(Reader::open(File::open(dest).unwrap()).is_ok());
    }
}

#[test]
fn recording_never_includes_login_connections() {
    let profiles: HashMap<_, _> = session::networks()
        .map(|(network, profile)| (network.label(), profile))
        .collect();
    for label in ["login", "uo-login"] {
        assert!(!profiles.contains_key(label));
    }
    for (label, enabled, opcode) in [
        ("world", cfg!(feature = "wow-wotlk"), PacketOpcode::U32(493)),
        ("uo-game", cfg!(feature = "uo"), PacketOpcode::U8(0x91)),
        (
            "openarena",
            cfg!(feature = "oa"),
            PacketOpcode::Text("connect".into()),
        ),
    ] {
        assert_eq!(profiles.contains_key(label), enabled, "{label}");
        if let Some(profile) = profiles.get(label) {
            let mut p = packet("UNKNOWN");
            p.set_opcode(opcode);
            assert!(!(profile.allowed)(&p));
        }
    }
}

#[test]
fn recording_handles_each_opcode_shape_and_truncated_input() {
    for op in [
        PacketOpcode::None,
        0u8.into(),
        33u16.into(),
        555u32.into(),
        u64::MAX.into(),
        "NAME".into(),
        vec![1, 3].into(),
    ] {
        let mut p = packet("test");
        p.set_opcode(op);
        p.set_json(r#"{"reader":42}"#.into());
        p.metadata.decompressed = true;
        p.metadata.msb_first = true;
        p.metadata.offsets_info.insert(
            "reader".into(),
            crate::client::MetadataValue { offset: 1, size: 2 },
        );
        p.metadata.bit_ranges.insert("reader".into(), 9..22);
        let (bytes, offset) = session::incoming(&p).unwrap();
        for len in 0..offset {
            assert!(session::decode_incoming(&bytes[..len]).is_err());
        }
        let decoded = session::decode_incoming(&bytes).unwrap();
        assert_eq!(
            serde_json::to_value(&p).unwrap(),
            serde_json::to_value(decoded).unwrap()
        );
    }
}

#[tokio::test]
async fn recording_owner_cancellation_seals_even_if_context_keeps_recorder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aborted.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone())))).unwrap();
    let ctx = SharedContext::default();
    capture(&recorder, &ctx).await;
    drop(worker);
    tokio::time::timeout(std::time::Duration::from_secs(3), recorder.sender.closed())
        .await
        .unwrap();
    let reader = Reader::open(File::open(path).unwrap()).unwrap();
    assert!(!reader.recovered());
    assert_eq!(reader.index().len(), 1);
}

#[tokio::test]
async fn recording_snapshot_follows_original_file_not_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recording.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone())))).unwrap();
    let ctx = SharedContext::default();
    capture(&recorder, &ctx).await;
    std::fs::rename(&path, dir.path().join("original.ten")).unwrap();
    std::fs::write(&path, b"unrelated file").unwrap();
    for name in ["one.ten", "two.ten"] {
        let copy = dir.path().join(name);
        recorder.save(copy.clone()).await.unwrap();
        let mut reader = Reader::open(File::open(copy).unwrap()).unwrap();
        assert_eq!(reader.read_block(0).unwrap().records().count(), 5);
    }
    recorder.finish(worker).await.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"unrelated file");
}

#[test]
fn recording_spill_keeps_a_private_readable_prefix() {
    use std::io::Write;
    let mut store = Storage::Ram {
        data: vec![1, 2],
        spill_at: 2,
    };
    store.write_all(&[3, 4]).unwrap();
    let Storage::Disk { reader, .. } = store else {
        panic!("Expected temporary file")
    };
    let mut file = reader.lock().unwrap();
    assert_eq!(
        std::io::read_to_string(&mut *file).unwrap().as_bytes(),
        [1, 2, 3, 4]
    );
}

#[tokio::test]
async fn recording_queue_limit_and_full_prefix_are_visible_and_recoverable() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings {
        mode: Mode::Memory,
        memory_mib: 1,
        ..Default::default()
    };
    let (recorder, worker) = Recorder::start(settings.clone(), None).unwrap();
    let ctx = SharedContext::default();
    capture(&recorder, &ctx).await;
    let id = recorder.streams[LABEL].id;
    let bytes = vec![0; settings.memory_bytes() / 4 + 1];
    let result = recorder.send(id, session::INCOMING, 0, bytes);
    assert!(recorder.check(result).is_none());
    assert!(recorder.error().unwrap().contains("queue byte limit"));
    let saved = dir.path().join("partial.ten");
    recorder.save(saved.clone()).await.unwrap();
    assert!(recorder.finish(worker).await.is_err());
    let mut reader = Reader::open(File::open(saved).unwrap()).unwrap();
    assert_eq!(reader.read_block(0).unwrap().records().count(), 5);
}

#[tokio::test]
async fn recording_configured_limit_keeps_a_sealed_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("limited.ten");
    let settings = Settings {
        disk_mib: 1,
        ..Default::default()
    };
    let (recorder, worker) = Recorder::start(settings, Some(RecordTo(Some(path.clone())))).unwrap();
    capture(&recorder, &SharedContext::default()).await;
    recorder.save(dir.path().join("first.ten")).await.unwrap();
    // Incompressible data fills the quota while the last block is still pending.
    let bytes = (0..400_000u32)
        .flat_map(|i| i.wrapping_mul(2654435761).to_le_bytes())
        .collect::<Vec<_>>();
    recorder
        .send(recorder.streams[LABEL].id, session::INCOMING, 1000, bytes)
        .unwrap();
    assert!(recorder.finish(worker).await.is_err());
    assert!(recorder.error().unwrap().contains("size limit"));
    assert_eq!(recorder.summary().packets, 3);
    let mut reader = Reader::open(File::open(path).unwrap()).unwrap();
    assert!(!reader.recovered());
    assert_eq!(reader.index().len(), 1);
    assert_eq!(reader.read_block(0).unwrap().records().count(), 5);
}
