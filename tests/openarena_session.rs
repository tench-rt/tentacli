#![cfg(feature = "oa")]

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use tentacli::client::prelude::*;
use tentacli::plugins::games::openarena::{OpenArenaPlugin, Processors, config::Config};
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

struct Client {
    context: Arc<RwLock<CtxMap>>,
    events: async_broadcast::Receiver<OrderedOutput>,
    cancel: CancellationToken,
    task: Task,
}

impl Client {
    fn start(cfg: Config) -> Self {
        Self::start_with_context(cfg, CtxMap::default())
    }

    fn start_with_context(cfg: Config, ctx: CtxMap) -> Self {
        let context = Arc::new(RwLock::new(ctx));
        let cancel = CancellationToken::new();
        let (output, events) = async_broadcast::broadcast(128);
        let (tx, rx) = mpsc::channel(16);
        let (packets, queue) = mpsc::channel(16);
        let plugin = Arc::new(OpenArenaPlugin::new(cfg).unwrap());
        let task = plugin.connect(
            rx,
            tx,
            packets,
            queue,
            output,
            cancel.clone(),
            context.clone(),
        );
        Self {
            context,
            events,
            cancel,
            task,
        }
    }

    async fn stop(self) {
        self.cancel.cancel();
        timeout(Duration::from_secs(3), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let source = Processors.object_source().unwrap();
        assert!((source.list)(&*self.context.read().await).is_empty());
    }

    async fn packet(&mut self, name: &str) -> Result<(Packet, Value)> {
        timeout(Duration::from_secs(3), async {
            loop {
                let event = self.events.recv().await?;
                let mut selected = None;
                for output in event.outputs.iter() {
                    match output {
                        HandlerOutput::Packets(batch) => {
                            // Validate both directions, including idle CLC_MOVE
                            // commands seen while waiting for the next snapshot.
                            for packet in batch {
                                let json = check_offsets(packet)?;
                                if packet.metadata.packet_name == name {
                                    selected = Some((packet.clone(), json));
                                }
                            }
                        }
                        HandlerOutput::Messages(messages) => {
                            for m in messages {
                                if matches!(m.msg_type, MsgType::Error) {
                                    anyhow::bail!("{}", m.text)
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(packet) = selected {
                    return Ok(packet);
                }
            }
        })
        .await?
    }
}

// Read the highlighted bits independently of the Huffman and delta readers.
// The same checks run against the fixture and the live spectator stream.
fn check_value(
    packet: &Packet,
    path: &str,
    bits: std::ops::Range<usize>,
    value: &Value,
) -> Result<()> {
    if !(path.starts_with("snapshot/")
        || path.starts_with("gamestate/baselines/")
        || path.starts_with("usercmd/"))
        || !(value.is_number() || value.is_boolean())
    {
        return Ok(());
    }
    let width = bits.len();
    ensure!(width <= 32, "Oversized scalar {path}");
    let raw = bits.rev().fold(0_u32, |v, bit| {
        v << 1 | u32::from((packet.content.body[bit / 8] >> (bit % 8)) & 1)
    });
    let key = path.rsplit('/').next().unwrap();
    if let Some(flag) = value.as_bool() {
        let expected = match key {
            "active" => raw == 0,
            "delta" => raw == 2, // CLC_MOVE versus CLC_MOVE_NO_DELTA
            _ => raw != 0,
        };
        ensure!(flag == expected, "Wrong flag bits for {path}");
    } else if let Some(n) = value.as_i64() {
        let expected = match key {
            "interval_ms" | "interval_variation_ms" => n / 100,
            _ => n,
        };
        ensure!(
            raw == expected as u32 & (u32::MAX >> (32 - width)),
            "Wrong integer bits for {path}"
        );
    } else if let Some(n) = value.as_f64() {
        let expected = match (key, width) {
            ("camera_roll_deg", _) => raw as f64 * 360.0 / 256.0,
            (_, 1) => 0.0,
            (_, 13) => raw as f64 - 4096.0,
            (_, 32) => f32::from_bits(raw) as f64,
            _ => anyhow::bail!("Unexpected float encoding for {path}"),
        };
        ensure!(n as f32 == expected as f32, "Wrong float bits for {path}");
    }
    Ok(())
}

fn check_offsets(packet: &Packet) -> Result<Value> {
    let name = &packet.metadata.packet_name;
    let json: Value = serde_json::from_str(&packet.content.json)?;
    let mut records = Vec::new();
    ensure!(
        packet.content.encoded_body.is_none(),
        "Retained transport bytes for {name}"
    );
    for path in packet.metadata.offsets_info.keys() {
        let bits = packet
            .field_bits(path)
            .with_context(|| format!("Bad {name} field {path}"))?;
        let value = json
            .pointer(&format!("/{path}"))
            .with_context(|| format!("Unmapped {name} field {path}"))?;
        check_value(packet, path, bits.clone(), value)?;
        // A service may repeat or be interleaved with other commands.
        // Count each top-level record once, without its children or aliases.
        if path
            .split_once('/')
            .is_none_or(|(_, key)| key.parse::<usize>().is_ok())
        {
            records.push((bits, path));
        }
    }
    for path in packet.metadata.bit_ranges.keys() {
        ensure!(
            packet.metadata.offsets_info.contains_key(path),
            "Missing {name} bytes for {path}"
        );
    }
    if json.get("message_end").is_some() {
        ensure!(packet.metadata.decompressed, "Compressed body for {name}");
        ensure!(!packet.metadata.offsets_info.contains_key("padding_bits"));
        records.sort_unstable_by_key(|(bits, _)| bits.start);
        let mut next = 0;
        for (bits, path) in records {
            ensure!(
                next == bits.start,
                "{name} {path} starts at bit {}, expected {next}",
                bits.start
            );
            next = bits.end;
        }
        ensure!(
            next.div_ceil(8) == packet.content.body.len(),
            "Unmapped {name} tail at bit {next}"
        );
    }
    for event in Processors.activity_source().unwrap()(packet).events {
        ensure!(
            packet.metadata.offsets_info.contains_key(&event.path),
            "Unmapped {} path {}",
            event.kind,
            event.path
        );
        for id in event.objects {
            ensure!(
                Processors.object_source().unwrap().mentions(&json, id),
                "Missing {} reference to {id}",
                event.kind
            );
        }
    }
    Ok(json)
}

async fn recv(socket: &tokio::net::UdpSocket) -> Result<Vec<u8>> {
    let mut buffer = vec![0; 1400];
    let len = timeout(Duration::from_secs(3), socket.recv(&mut buffer)).await??;
    buffer.truncate(len);
    Ok(buffer)
}

#[tokio::test]
async fn openarena_udp_session_tracks_zero_slot_and_releases_it_on_shutdown() -> Result<()> {
    // Synthetic legacy 71 datagrams. Server challenge 77, server ID 17,
    // map "arena", bot 0 and spectator 1. No game files or daemon required.
    const GAMESTATE: &[u8] = &[
        1, 0, 0, 0, 170, 72, 85, 182, 82, 55, 136, 31, 132, 140, 191, 68, 58, 192, 171, 68, 138,
        140, 111, 55, 55, 96, 163, 78, 119, 67, 58, 56, 77, 119, 14, 245, 56, 32, 116, 224, 160,
        87, 133, 60, 32, 145, 119, 216, 173, 101, 64, 191, 20, 186, 148, 165, 20, 82, 125, 88, 0,
        128, 47, 187, 41, 182, 235, 223, 160, 37, 220, 64, 139, 234, 207, 125, 40, 53, 82, 47, 238,
        80, 135, 82, 247, 32, 145, 230, 38, 73,
    ];
    const CREATE: &[u8] = &[
        2, 0, 0, 0, 170, 255, 37, 85, 90, 117, 126, 157, 72, 191, 209, 227, 79,
    ];
    const MOVE: &[u8] = &[3, 0, 0, 0, 170, 255, 26, 234, 24, 239, 6, 5, 179, 135, 68];
    const REMOVE: &[u8] = &[4, 0, 0, 0, 170, 127, 124, 117, 226, 185, 45, 76];
    const DISCONNECT: &[u8] = &[
        88, 212, 80, 85, 53, 116, 171, 151, 80, 242, 30, 207, 106, 104, 152, 70, 63, 213, 88,
    ];

    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    let mut cfg: Config = toml::from_str(include_str!(
        "../src/plugins/games/openarena/connection.toml"
    ))?;
    cfg.connection.host = server.local_addr()?.to_string();
    let guid = cfg.connection.guid.clone();
    #[cfg(feature = "recording")]
    let (recorder, worker, dir, mut client) = {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("arena.ten");
        let (recorder, worker) = Recorder::start(Settings::default(), Some(RecordTo(Some(path))))?;
        let mut ctx = CtxMap::new();
        ctx.insert(recorder.clone());
        (recorder, worker, dir, Client::start_with_context(cfg, ctx))
    };
    #[cfg(not(feature = "recording"))]
    let mut client = Client::start(cfg);
    let mut buffer = [0; 512];
    let (len, peer) = timeout(Duration::from_secs(3), server.recv_from(&mut buffer)).await??;
    let query = std::str::from_utf8(&buffer[4..len])?;
    assert_eq!(&buffer[..4], &[255; 4]);
    assert!(query.starts_with("getchallenge "));
    let nonce = query.split_ascii_whitespace().nth(1).unwrap();
    server.connect(peer).await?;
    let mut challenge = vec![255; 4];
    challenge.extend(format!("challengeResponse 77 {nonce} 71").bytes());
    server.send(&challenge).await?;
    let wire = recv(&server).await?;
    assert!(wire.starts_with(b"\xff\xff\xff\xffconnect "));
    let (connect, json) = client.packet("CONNECT").await?;
    assert_eq!(wire.len(), connect.metadata.packet_size);
    assert!(!connect.content.json.contains(&guid));
    assert!(!String::from_utf8_lossy(&connect.content.body).contains(&guid));
    assert_eq!(json["team"], "spectator");
    server.send(b"\xff\xff\xff\xffconnectResponse 77").await?;
    assert_eq!(&recv(&server).await?[..4], &1u32.to_le_bytes());

    let source = Processors.object_source().unwrap();
    server.send(GAMESTATE).await?;
    let (game, json) = client.packet("SVC_GAMESTATE").await?;
    for (field, text) in [("map", "arena"), ("server_id", "17")] {
        let bits = game.field_bits(&format!("gamestate/{field}")).unwrap();
        assert_eq!(
            &game.content.body[bits.start / 8..bits.end / 8],
            text.as_bytes()
        );
    }
    assert_eq!(json["gamestate"]["map"], "arena");
    assert_eq!(json["gamestate"]["configstrings"][2]["bot_skill"], 3.0);
    assert!((source.list)(&*client.context.read().await).is_empty());
    assert_eq!(&recv(&server).await?[..4], &2u32.to_le_bytes());
    for (i, frame) in [CREATE, MOVE, REMOVE].into_iter().enumerate() {
        server.send(frame).await?;
        let (packet, json) = client.packet("SVC_SNAPSHOT").await?;
        let key = "snapshot/entities/0/entity_id";
        assert_eq!(source.selected_id(&json, key), Some(0));
        assert!(source.mentions(&json, 0));
        assert!(!source.mentions(&json, 1023));
        // A zero ID still takes all ten bits after decompression.
        let range = packet.field_bits(key).unwrap();
        assert_eq!(range.len(), 10);
        assert!(
            range
                .into_iter()
                .all(|bit| packet.content.body[bit / 8] & (1 << (bit % 8)) == 0)
        );
        let state = (source.inspect)(&*client.context.read().await, 0);
        if i == 2 {
            assert!(state.is_none());
            assert_eq!(json["snapshot"]["entities"][0]["change"], "REMOVE");
        } else {
            let state = state.unwrap();
            assert_eq!(state["name"], "Angel");
            assert_eq!(state["is_bot"], true);
            assert_eq!(state["x"], [100.0, 105.0][i]);
        }
        assert_eq!(&recv(&server).await?[..4], &(3 + i as u32).to_le_bytes());
    }
    client.stop().await;
    let final_packet = recv(&server).await?;
    assert_eq!(&final_packet[..4], &6u32.to_le_bytes());
    assert_eq!(&final_packet[6..], DISCONNECT);
    #[cfg(feature = "recording")]
    {
        use tentacli::plugins::utils::session;
        recorder.finish(worker).await?;
        let path = dir.path().join("arena.ten");
        let mut file = session::ten::Reader::open(std::fs::File::open(&path)?)?;
        let mut tags = Vec::new();
        for index in 0..file.index().len() {
            for row in file.read_block(index)?.records() {
                assert!(!row.data.windows(guid.len()).any(|s| s == guid.as_bytes()));
                tags.push(row.tag);
            }
        }
        let mut expected = vec![session::BEGIN];
        for _ in 0..4 {
            expected.extend([session::INCOMING, session::OUTGOING]);
        }
        expected.push(session::END);
        assert_eq!(tags, expected);
        #[cfg(feature = "replay")]
        check_replay(path).await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires a local OpenArena server and openarena/connection.toml"]
async fn openarena_local_spectator() -> Result<()> {
    let cfg = Config::load()?;
    ensure!(
        cfg.connection.host.starts_with("127.0.0.1:"),
        "Local test requires loopback"
    );
    let mut client = Client::start(cfg);
    let observed = timeout(Duration::from_secs(35), observe(&mut client)).await;
    client.stop().await;
    observed?
}

async fn observe(client: &mut Client) -> Result<()> {
    let source = Processors.object_source().unwrap();
    let (_, game) = client.packet("SVC_GAMESTATE").await?;
    let id = game["gamestate"]["client_id"].as_u64().unwrap();
    let bots = game["gamestate"]["configstrings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["is_bot"] == true)
        .count();
    let mut active = 0;
    let mut delta = false;
    let mut changes = 0;
    let mut positions = std::collections::BTreeMap::new();
    let mut visible = std::collections::BTreeSet::new();
    let mut activity = std::collections::BTreeMap::new();
    loop {
        let (packet, json) = client.packet("SVC_SNAPSHOT").await?;
        for event in Processors.activity_source().unwrap()(&packet).events {
            *activity.entry(event.kind).or_insert(0) += 1;
        }
        let ctx = client.context.read().await;
        let Some(me) = (source.inspect)(&ctx, id) else {
            // Primed clients receive inactive snapshots while loading.
            continue;
        };
        ensure!(me["team"] == "SPECTATOR", "Not a spectator");
        if active == 0 {
            println!("Spectator stats: {}", me["stats"]);
        }
        active += 1;
        delta |= json["snapshot"]["base_sequence"].is_number()
            && json["snapshot"]["missing_base"].is_null();
        for row in (source.list)(&ctx) {
            visible.insert(row.kind);
            if active == 1 && matches!(row.kind, "Mover" | "TeleportTrigger" | "PushTrigger") {
                let view = (source.inspect)(&ctx, row.id).unwrap();
                if view["map_class"] == "func_button" {
                    ensure!(
                        view["description"].is_string(),
                        "Missing button description"
                    );
                    ensure!(
                        matches!(view["activation"].as_str(), Some("SHOOT" | "TOUCH")),
                        "Missing button activation"
                    );
                }
                println!(
                    "{} #{} at {:?} {} → {}",
                    row.name, row.id, row.position, view["description"], view["targets"]
                );
            }
            if row.id != id
                && row.kind == "Player"
                && let Some(old) = positions.insert(row.id, row.position)
                && old != row.position
            {
                changes += 1;
            }
        }
        // Remote players may be outside the spectator's visibility set.
        if active >= 60 && (bots == 0 || changes > 15 || active >= 400) {
            println!(
                "{active} snapshots, types {visible:?}, {bots} bots, {} other players in view, {changes} remote player movements",
                positions.len()
            );
            ensure!(delta, "No delta snapshot received");
            println!("Activity: {activity:?}");
            return Ok(());
        }
    }
}

#[cfg(all(feature = "recording", feature = "replay"))]
async fn check_replay(path: std::path::PathBuf) -> Result<()> {
    use tentacli::plugins::utils::replay::{Input, Replay};
    let (output, mut rx) = async_broadcast::broadcast(16);
    let cancel = CancellationToken::new();
    let mut ctx = CtxMap::new();
    ctx.insert(Input {
        path: Some(path),
        realtime: Some(false),
    });
    let context = Arc::new(RwLock::new(ctx));
    let tasks = Replay.get_tasks(rx.clone(), Arc::default(), cancel.clone(), context.clone())?;
    drop(output);
    let mut states = Vec::new();
    let mut sent = 0;
    while let Ok(event) = timeout(Duration::from_secs(5), rx.recv()).await? {
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => {
                    for p in batch {
                        if p.metadata.packet_type == PacketType::Outgoing {
                            sent += 1;
                            continue;
                        }
                        let data = check_offsets(p)?;
                        if let Some(snapshot) = data.get("snapshot") {
                            states.push(snapshot["entities"][0]["change"].clone());
                        }
                    }
                }
                HandlerOutput::Messages(ms) => {
                    assert!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                }
                _ => {}
            }
        }
    }
    for task in tasks {
        task.await??;
    }
    assert_eq!(states, ["ADD", "UPDATE", "REMOVE"]);
    assert_eq!(sent, 4);
    let source = Processors.object_source().unwrap();
    assert!((source.list)(&*context.read().await).is_empty());
    Ok(())
}
