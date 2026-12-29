#![cfg(feature = "mindustry")]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use tentacli::client::prelude::*;
use tentacli::plugins::games::mindustry::{MindustryPlugin, config::Config};
use tentacli::plugins::games::mindustry::{
    Processors,
    opcodes::{Framework, Opcode},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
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
    fn start(config: Config, ctx: CtxMap) -> Result<Self> {
        let context = Arc::new(RwLock::new(ctx));
        let cancel = CancellationToken::new();
        let (output, events) = async_broadcast::broadcast(256);
        let (tx, rx) = mpsc::channel(16);
        let (packets, queue) = mpsc::channel(16);
        let plugin = Arc::new(MindustryPlugin::new(config)?);
        let task = plugin.connect(
            rx,
            tx,
            packets,
            queue,
            output,
            cancel.clone(),
            context.clone(),
        );
        Ok(Self {
            context,
            events,
            cancel,
            task,
        })
    }

    async fn packet(&mut self, name: &str) -> Result<Packet> {
        timeout(Duration::from_secs(5), async {
            loop {
                let event = self.events.recv().await?;
                for output in event.outputs.iter() {
                    match output {
                        HandlerOutput::Packets(batch) => {
                            if let Some(packet) =
                                batch.iter().find(|p| p.metadata.packet_name == name)
                            {
                                return Ok(packet.clone());
                            }
                        }
                        HandlerOutput::Messages(ms) => ensure!(
                            !ms.iter().any(|m| matches!(m.msg_type, MsgType::Error)),
                            "{ms:?}"
                        ),
                        _ => {}
                    }
                }
            }
        })
        .await?
    }

    async fn stop(self) -> Result<()> {
        self.cancel.cancel();
        timeout(Duration::from_secs(3), self.task).await???;
        let source = Processors.object_source().unwrap();
        assert!((source.list)(&*self.context.read().await).is_empty());
        Ok(())
    }
}

#[tokio::test]
#[ignore = "requires a hosted Mindustry 160.9 map on loopback"]
async fn mindustry_local_observer() -> Result<()> {
    let config: Config = ConfigParser::parse_from_file("mindustry/connection.toml")?;
    ensure!(
        config.connection.host.starts_with("127.0.0.1:"),
        "Requires loopback"
    );
    let ctx = CtxMap::default();
    #[cfg(feature = "recording")]
    let mut ctx = ctx;
    #[cfg(feature = "recording")]
    let recorder = if let Some(path) = std::env::var_os("MINDUSTRY_TEST_RECORDING") {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let (recorder, worker) =
            Recorder::start(Settings::default(), Some(RecordTo(Some(path.into()))))?;
        ctx.insert(recorder.clone());
        Some((recorder, worker))
    } else {
        None
    };
    let mut client = Client::start(config, ctx)?;
    let mut seen = BTreeMap::<String, usize>::new();
    let mut errors = vec![];
    let result = timeout(Duration::from_secs(20), async {
        loop {
            let event = client.events.recv().await?;
            for output in event.outputs.iter() {
                match output {
                    HandlerOutput::Packets(batch) => {
                        for packet in batch {
                            let name = &packet.metadata.packet_name;
                            *seen.entry(name.clone()).or_default() += 1;
                            if name == "WORLD_STREAM" {
                                eprintln!("World: {} expanded bytes", packet.content.body.len());
                            }
                        }
                    }
                    HandlerOutput::Messages(ms) => {
                        for msg in ms {
                            if matches!(msg.msg_type, MsgType::Error) {
                                errors.push(msg.text.clone());
                            }
                        }
                    }
                    HandlerOutput::Disconnected { reason, .. } => {
                        anyhow::bail!("Disconnected: {reason:?}")
                    }
                    _ => {}
                }
            }
            if seen.get("ENTITY_SNAPSHOT").copied().unwrap_or_default() >= 80 || !errors.is_empty()
            {
                return Ok::<(), anyhow::Error>(());
            }
        }
    })
    .await;
    client.stop().await?;
    #[cfg(feature = "recording")]
    if let Some((recorder, worker)) = recorder {
        recorder.finish(worker).await?;
    }
    eprintln!("Mindustry traffic: {seen:?}");
    ensure!(errors.is_empty(), "{errors:?}");
    result??;
    for name in [
        "WORLD_STREAM",
        "CONNECT_CONFIRM",
        "ENTITY_SNAPSHOT",
        "STATE_SNAPSHOT",
    ] {
        ensure!(seen.contains_key(name), "Missing {name}");
    }
    Ok(())
}

#[cfg(feature = "replay")]
async fn replay(path: std::path::PathBuf) -> Result<Vec<Packet>> {
    use tentacli::plugins::utils::replay::{Input, Replay};
    let (output, mut rx) = async_broadcast::broadcast(128);
    let cancel = CancellationToken::new();
    let mut ctx = CtxMap::new();
    ctx.insert(Input {
        path: Some(path),
        realtime: Some(false),
    });
    let context = Arc::new(RwLock::new(ctx));
    let tasks = Replay.get_tasks(rx.clone(), Arc::default(), cancel.clone(), context.clone())?;
    drop(output);
    let mut packets = vec![];
    while let Ok(event) = timeout(Duration::from_secs(8), rx.recv()).await? {
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => packets.extend_from_slice(batch),
                HandlerOutput::Messages(ms) => {
                    ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}");
                }
                _ => {}
            }
        }
    }
    for task in tasks {
        task.await??;
    }
    Ok(packets)
}

#[cfg(feature = "replay")]
#[tokio::test]
#[ignore = "requires a Mindustry .ten recording in MINDUSTRY_TEST_RECORDING"]
async fn mindustry_replay_local() -> Result<()> {
    let packets = replay(std::env::var_os("MINDUSTRY_TEST_RECORDING").unwrap().into()).await?;
    let mut seen = BTreeMap::<String, usize>::new();
    for p in &packets {
        let name = &p.metadata.packet_name;
        let n = seen.entry(name.clone()).or_default();
        if *n == 0 {
            eprintln!(
                "{name} {} bytes, {} ranges",
                p.content.body.len(),
                p.metadata.offsets_info.len()
            );
        }
        *n += 1;
    }
    eprintln!("Replayed {seen:?}");
    ensure!(
        seen.contains_key("WORLD_STREAM") && seen.contains_key("ENTITY_SNAPSHOT"),
        "Missing world"
    );
    Ok(())
}

fn rpc(id: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![id];
    bytes.extend((body.len() as u16).to_be_bytes());
    bytes.push(0);
    bytes.extend(body);
    bytes
}

async fn send(stream: &mut TcpStream, payload: &[u8]) -> Result<()> {
    stream.write_u16(payload.len() as u16).await?;
    stream.write_all(payload).await?;
    Ok(())
}

async fn receive(stream: &mut TcpStream) -> Result<Vec<u8>> {
    loop {
        let n = stream.read_u16().await?;
        let mut bytes = vec![0; n as usize];
        stream.read_exact(&mut bytes).await?;
        if bytes != Framework::KEEP_ALIVE.to_be_bytes() {
            return Ok(bytes);
        }
    }
}

fn utf(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u16).to_be_bytes());
    out.extend(text.as_bytes());
}

fn player(name: &str, x: f32, save: bool) -> Vec<u8> {
    let mut data = vec![];
    if save {
        data.extend(2u16.to_be_bytes());
    } // Player.write revision
    data.extend([0, 0]); // Admin, boosting
    data.extend(0x66ccffffu32.to_be_bytes());
    if save {
        data.push(0xff);
    } // No previous command
    data.extend(0f32.to_be_bytes());
    data.extend(0f32.to_be_bytes());
    data.push(1);
    utf(&mut data, name);
    data.extend((-1i16).to_be_bytes()); // No selected block
    data.extend(0i32.to_be_bytes());
    data.extend([0, 1, 0]); // Shooting, team, typing
    data.extend([0; 5]); // No unit
    data.extend(x.to_be_bytes());
    data.extend(24f32.to_be_bytes());
    data
}

fn world() -> Result<Vec<u8>> {
    use flate2::write::ZlibEncoder;
    use std::io::Write;
    let mut data = 2u32.to_be_bytes().to_vec();
    data.extend(0u32.to_be_bytes()); // No patches
    utf(&mut data, "{}"); // Rules
    utf(&mut data, "{}"); // Locales
    data.extend(1u16.to_be_bytes());
    utf(&mut data, "name");
    utf(&mut data, "Delta");
    data.extend(7i32.to_be_bytes()); // Wave
    data.extend(60f32.to_be_bytes());
    data.extend(1f64.to_be_bytes());
    data.extend([0; 16]); // Seeds
    data.extend(42i32.to_be_bytes());
    data.extend(player("Observer", 8., true));
    data.extend([2, 0]); // Two content tables, items first
    data.extend(1u16.to_be_bytes());
    utf(&mut data, "copper");
    data.push(1); // ContentType.block
    data.extend(4u16.to_be_bytes());
    utf(&mut data, "air");
    utf(&mut data, "core-shard");
    utf(&mut data, "sorter");
    utf(&mut data, "conveyor");
    data.extend(2u16.to_be_bytes()); // Width
    data.extend(1u16.to_be_bytes()); // Height
    data.extend([0, 0, 0, 0, 1]); // One floor run spanning two cells
    data.extend([0, 0, 0, 0]); // Empty first tile
    data.extend([0, 1, 1, 1]); // Core, building present, center
    let mut chunk = vec![1]; // Core revision
    chunk.extend(1100f32.to_be_bytes());
    chunk.extend([0x80, 1, 3, 1, 8, 255, 255]); // Rotation, team, version, enabled, modules, efficiency
    chunk.extend(f32::NAN.to_be_bytes());
    chunk.extend(f32::NAN.to_be_bytes());
    data.extend((chunk.len() as u32).to_be_bytes());
    data.extend(chunk);
    data.extend(0u16.to_be_bytes()); // No custom entity classes
    data.extend(1u32.to_be_bytes()); // One team
    data.extend(1u32.to_be_bytes()); // Sharded
    data.extend(1u32.to_be_bytes()); // One reconstruction plan
    for field in [0u16, 0, 0, 2] {
        data.extend(field.to_be_bytes()); // Tile (0, 0), rotation zero, sorter
    }
    data.extend([5, 0, 0, 0]); // Content, item, copper
    data.extend(1u32.to_be_bytes()); // One saved entity
    let mut fire = vec![10]; // EntityMapping.Fire
    fire.extend(81u32.to_be_bytes());
    fire.extend(1u16.to_be_bytes()); // Save revision
    fire.extend(600f32.to_be_bytes()); // Lifetime
    fire.extend(0u32.to_be_bytes()); // Tile (0, 0)
    fire.extend(30f32.to_be_bytes()); // Age
    fire.extend(0f32.to_be_bytes()); // x
    fire.extend(0f32.to_be_bytes()); // y
    data.extend((fire.len() as u32).to_be_bytes());
    data.extend(fire);
    let mut compressor = ZlibEncoder::new(vec![], flate2::Compression::fast());
    compressor.write_all(&data)?;
    Ok(compressor.finish()?)
}

async fn handshake(
    listener: &TcpListener,
    udp: &UdpSocket,
) -> Result<(TcpStream, std::net::SocketAddr, Vec<u8>)> {
    let (mut tcp, _) = listener.accept().await?;
    let mut registration = Framework::REGISTER_TCP.to_be_bytes().to_vec();
    registration.extend(321i32.to_be_bytes());
    send(&mut tcp, &registration).await?;
    let mut datagram = [0; 16];
    let (n, peer) = udp.recv_from(&mut datagram).await?;
    assert_eq!(&datagram[..n], &[0xfe, 3, 0, 0, 1, 65]);
    send(&mut tcp, &[0xfe, 3, 0, 0, 0, 0]).await?;
    let login = receive(&mut tcp).await?;
    assert_eq!(login[0], Opcode::CONNECT_PACKET);
    assert_eq!(&login[4..8], &160i32.to_be_bytes());
    let bytes = world()?;
    let mut begin = 33i32.to_be_bytes().to_vec();
    begin.extend((bytes.len() as u32).to_be_bytes());
    begin.push(Opcode::WORLD_STREAM);
    send(&mut tcp, &rpc(Opcode::STREAM_BEGIN, &begin)).await?;
    for part in bytes.chunks(37) {
        let mut chunk = 33i32.to_be_bytes().to_vec();
        chunk.extend((part.len() as u16).to_be_bytes());
        chunk.extend(part);
        send(&mut tcp, &rpc(Opcode::STREAM_CHUNK, &chunk)).await?;
    }
    assert_eq!(receive(&mut tcp).await?, rpc(Opcode::CONNECT_CONFIRM, &[]));
    Ok((tcp, peer, login))
}

#[tokio::test]
async fn mindustry_tcp_udp_live_session_and_ten_replay() -> Result<()> {
    timeout(Duration::from_secs(18), session()).await?
}

async fn session() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let udp = UdpSocket::bind(listener.local_addr()?).await?;
    let dir = tempfile::tempdir()?;
    let mut config: Config = ConfigParser::parse_from_string(
        include_str!("../src/plugins/games/mindustry/connection.toml").into(),
    )?;
    config.connection.host = listener.local_addr()?.to_string();
    config.connection.identity_file = dir.path().join("observer.id");
    let ctx = CtxMap::new();
    #[cfg(feature = "recording")]
    let (ctx, recorder, worker) = {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let (recorder, worker) = Recorder::start(
            Settings::default(),
            Some(RecordTo(Some(dir.path().join("mindustry.ten")))),
        )?;
        let mut ctx = ctx;
        ctx.insert(recorder.clone());
        (ctx, recorder, worker)
    };
    let mut client = Client::start(config, ctx)?;
    let source = Processors.object_source().unwrap();
    let (mut tcp, peer, login) = handshake(&listener, &udp).await?;
    let map = client.packet("WORLD_STREAM").await?;
    let decoded: serde_json::Value = serde_json::from_str(&map.content.json)?;
    assert_eq!(decoded["map"], "Delta");
    assert_eq!(decoded["buildings"][0]["name"], "core-shard");
    assert!(map.field_bits("buildings/0/health").is_some());
    assert_eq!(decoded["plans"][0]["block_name"], "sorter");
    assert_eq!(decoded["plans"][0]["config"]["name"], "copper");
    assert!(map.field_bits("plans/0/config/content_id").is_some());
    assert_eq!(decoded["entities"][0]["kind"], "Fire");
    assert_eq!(decoded["entities"][0]["time"], 30.);
    assert_eq!(
        (source.inspect)(&*client.context.read().await, 81).unwrap()["kind"],
        "Fire"
    );
    let end = map.content.body.len() * 8;
    assert_eq!(map.field_bits("entities/0/time"), Some(end - 96..end - 64));
    let mut records = vec![];
    for (id, name, x) in [(42u32, "Observer", 12.), (7, "Nova", 16.)] {
        records.extend(id.to_be_bytes());
        records.push(12); // Player sync class
        records.extend(player(name, x, false));
    }
    let mut body = 2u16.to_be_bytes().to_vec();
    body.extend((records.len() as u16).to_be_bytes());
    body.extend(records);
    let compressed = lz4_flex::block::compress(&body);
    let mut datagram = vec![Opcode::ENTITY_SNAPSHOT];
    datagram.extend((body.len() as u16).to_be_bytes());
    datagram.push(1);
    datagram.extend(compressed);
    udp.send_to(&datagram, peer).await?;
    let snapshot = client.packet("ENTITY_SNAPSHOT").await?;
    assert!(snapshot.metadata.decompressed);
    assert_eq!(snapshot.content.body, body);
    let activity = Processors.activity_source().unwrap()(&snapshot);
    assert_eq!(activity.events.len(), 2);
    assert_eq!(activity.events[1].objects, [7]);
    assert!(snapshot.field_bits(&activity.events[1].path).is_some());
    assert_eq!(
        (source.inspect)(&*client.context.read().await, 7).unwrap()["name"],
        "Nova"
    );
    // The core is synchronized separately. A newly placed allied conveyor should
    // cause a read-only UDP request containing just its packed tile, even for (0, 0).
    let mut tile = 0u32.to_be_bytes().to_vec();
    tile.extend(3u16.to_be_bytes()); // Conveyor
    tile.push(1); // Sharded
    tile.extend(0i32.to_be_bytes());
    send(&mut tcp, &rpc(Opcode::SET_TILE, &tile)).await?;
    client.packet("SET_TILE").await?;
    let mut request = [0; 32];
    let (n, from) = timeout(Duration::from_secs(2), udp.recv_from(&mut request)).await??;
    assert_eq!(peer, from);
    assert_eq!(
        &request[..n],
        rpc(Opcode::REQUEST_BLOCK_SNAPSHOT, &0u32.to_be_bytes())
    );
    let mut block = 0u32.to_be_bytes().to_vec();
    block.extend(3u16.to_be_bytes());
    block.extend(45f32.to_be_bytes()); // Health
    block.extend([0x80, 1, 3, 1, 9]); // Rotation, team, version, enabled, items
    block.extend(1u16.to_be_bytes());
    block.extend(0u16.to_be_bytes());
    block.extend(1i32.to_be_bytes()); // One copper
    block.extend([255, 255]); // Efficiencies
    block.extend(1u32.to_be_bytes()); // Belt contents
    block.extend(0u16.to_be_bytes());
    block.extend([0, 24]); // Lateral and longitudinal offsets
    let mut reply = 1u16.to_be_bytes().to_vec();
    reply.extend((block.len() as u16).to_be_bytes());
    reply.extend(block);
    udp.send_to(&rpc(Opcode::BLOCK_SNAPSHOT, &reply), peer)
        .await?;
    let inventory = client.packet("BLOCK_SNAPSHOT").await?;
    let payload: serde_json::Value = serde_json::from_str(&inventory.content.json)?;
    let stack = source
        .selected_id(&payload, "buildings/0/item_stack_ids/0")
        .unwrap();
    let item = (source.inspect)(&*client.context.read().await, stack).unwrap();
    assert_eq!(item["name"], "copper");
    assert_eq!(item["tile"], 0);
    assert_eq!(item["amount"], 1); // No double counting of belt and module
    send(
        &mut tcp,
        &rpc(Opcode::PLAYER_DISCONNECT, &7u32.to_be_bytes()),
    )
    .await?;
    client.packet("PLAYER_DISCONNECT").await?;
    assert!((source.inspect)(&*client.context.read().await, 7).is_none());
    // Replay the earlier UDP datagram after the TCP disconnect. It stays
    // inspectable in Packets without resurrecting Nova or emitting a spawn.
    udp.send_to(&datagram, peer).await?;
    let late = client.packet("ENTITY_SNAPSHOT").await?;
    assert!((source.inspect)(&*client.context.read().await, 7).is_none());
    assert!(
        Processors.activity_source().unwrap()(&late)
            .events
            .iter()
            .all(|e| !e.objects.contains(&7))
    );
    send(&mut tcp, &rpc(Opcode::WORLD_DATA_BEGIN, &[])).await?;
    client.packet("WORLD_DATA_BEGIN").await?;
    assert!((source.list)(&*client.context.read().await).is_empty());
    drop(tcp);
    // A real TCP close must retire the paired UDP socket and start a fresh handshake.
    loop {
        let event = client.events.recv().await?;
        if let Some(reason) = event.outputs.iter().find_map(|output| match output {
            HandlerOutput::Disconnected {
                reason,
                retry: Some(("mindustry", _)),
            } => Some(reason),
            _ => None,
        }) {
            assert!(matches!(reason, DisconnectReason::PeerClosed));
            break;
        }
    }
    let (_tcp, _peer, next) = handshake(&listener, &udp).await?;
    assert_eq!(login, next);
    client.packet("WORLD_STREAM").await?;
    client.stop().await?;
    #[cfg(feature = "recording")]
    {
        use tentacli::plugins::utils::session;
        recorder.finish(worker).await?;
        let path = dir.path().join("mindustry.ten");
        let mut file = session::ten::Reader::open(std::fs::File::open(&path)?)?;
        let mut starts = 0;
        for i in 0..file.index().len() {
            for rec in file.read_block(i)?.records() {
                if rec.tag == session::BEGIN {
                    starts += 1;
                }
                if rec.tag == session::OUTGOING {
                    assert!(!rec.data.windows(14).any(|s| s == b"CONNECT_PACKET"));
                }
            }
        }
        assert_eq!(starts, 2);
        #[cfg(feature = "replay")]
        {
            let packets = replay(path).await?;
            let first_map = packets
                .iter()
                .find(|p| p.metadata.packet_name == "WORLD_STREAM")
                .unwrap();
            assert_eq!(first_map.content.json, map.content.json);
            assert_eq!(
                first_map.field_bits("entities/0/time"),
                map.field_bits("entities/0/time")
            );
            assert_eq!(
                packets
                    .iter()
                    .filter(|p| p.metadata.packet_name == "WORLD_STREAM")
                    .count(),
                2
            );
            let replayed_inventory = packets
                .iter()
                .find(|p| p.metadata.packet_name == "BLOCK_SNAPSHOT")
                .unwrap();
            assert_eq!(replayed_inventory.content.json, inventory.content.json);
            assert_eq!(
                replayed_inventory.field_bits("buildings/0/belt/0/item"),
                inventory.field_bits("buildings/0/belt/0/item")
            );
            let restored = packets
                .iter()
                .find(|p| p.metadata.packet_name == "ENTITY_SNAPSHOT")
                .unwrap();
            assert_eq!(restored.content.json, snapshot.content.json);
            let restored_late = packets
                .iter()
                .rev()
                .find(|p| p.metadata.packet_name == "ENTITY_SNAPSHOT")
                .unwrap();
            assert_eq!(restored_late.content.json, late.content.json);
            assert_eq!(
                restored.field_bits("entities/1/x"),
                snapshot.field_bits("entities/1/x")
            );
        }
    }
    Ok(())
}
