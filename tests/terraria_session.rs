#![cfg(feature = "terraria")]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use tentacli::client::prelude::*;
use tentacli::plugins::games::terraria::{Processors, TerrariaPlugin, config::Config};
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
        let (output, events) = async_broadcast::broadcast(1024);
        let (tx, rx) = mpsc::channel(16);
        let (packets, queue) = mpsc::channel(16);
        let plugin = Arc::new(TerrariaPlugin::new(config)?);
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

    async fn batch(&mut self) -> Result<Vec<Packet>> {
        let event = timeout(Duration::from_secs(8), self.events.recv()).await??;
        let mut packets = vec![];
        for output in event.outputs.iter() {
            match output {
                HandlerOutput::Packets(batch) => packets.extend_from_slice(batch),
                HandlerOutput::Messages(ms) => {
                    ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                }
                HandlerOutput::Disconnected { reason, .. } => {
                    anyhow::bail!("Disconnected: {reason:?}")
                }
                _ => {}
            }
        }
        Ok(packets)
    }

    async fn stop(self) -> Result<()> {
        self.cancel.cancel();
        timeout(Duration::from_secs(3), self.task).await???;
        let source = Processors.object_source().unwrap();
        assert!((source.list)(&*self.context.read().await).is_empty());
        Ok(())
    }
}

fn config() -> Result<Config> {
    ConfigParser::parse_from_string(
        include_str!("../src/plugins/games/terraria/connection.toml").into(),
    )
}

#[cfg(feature = "replay")]
async fn replay(path: std::path::PathBuf) -> Result<(Vec<Packet>, Arc<RwLock<CtxMap>>)> {
    use tentacli::plugins::utils::replay::{Input, Replay};
    let (output, mut rx) = async_broadcast::broadcast(1024);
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
    while let Ok(event) = timeout(Duration::from_secs(12), rx.recv()).await? {
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => packets.extend_from_slice(batch),
                HandlerOutput::Messages(ms) => {
                    ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                }
                _ => {}
            }
        }
    }
    for task in tasks {
        task.await??;
    }
    Ok((packets, context))
}

#[tokio::test]
#[ignore = "requires a vanilla Terraria 1.4.6.2 dedicated server on loopback"]
async fn terraria_local_observer() -> Result<()> {
    let mut config = config()?;
    if let Ok(port) = std::env::var("TERRARIA_TEST_PORT") {
        config.connection.host = format!("127.0.0.1:{}", port.parse::<u16>()?);
    }
    config.connection.password = std::env::var("TERRARIA_TEST_PASSWORD").unwrap_or_default();
    let ctx = CtxMap::default();
    #[cfg(feature = "recording")]
    let mut ctx = ctx;
    #[cfg(feature = "recording")]
    let dir = tempfile::tempdir()?;
    #[cfg(feature = "recording")]
    let path = std::env::var_os("TERRARIA_TEST_RECORDING")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.path().join("live.ten"));
    #[cfg(feature = "recording")]
    let (recorder, worker) = {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let (recorder, worker) =
            Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
        ctx.insert(recorder.clone());
        (recorder, worker)
    };
    let mut client = Client::start(config, ctx)?;
    let mut seen = BTreeMap::<String, usize>::new();
    let mut first_npc = None;
    let mut first_world = None;
    let observe = std::env::var("TERRARIA_TEST_SECONDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(3);
    let mut ready = None;
    let result = timeout(Duration::from_secs(observe + 25), async {
        loop {
            for packet in client.batch().await? {
                let name = &packet.metadata.packet_name;
                *seen.entry(name.clone()).or_default() += 1;
                if packet.metadata.packet_type != PacketType::Incoming {
                    continue;
                }
                match name.as_str() {
                    "WORLD_DATA" if first_world.is_none() => first_world = Some(packet),
                    "SYNC_NPC" if first_npc.is_none() => first_npc = Some(packet),
                    "FINISHED_CONNECTING_TO_SERVER" => ready = Some(tokio::time::Instant::now()),
                    _ => {}
                }
            }
            if ready.is_some_and(|start| start.elapsed().as_secs() >= observe) {
                break;
            }
        }
        Ok::<(), anyhow::Error>(())
    })
    .await;
    let objects = (Processors.object_source().unwrap().list)(&*client.context.read().await);
    client.stop().await?;
    #[cfg(feature = "recording")]
    recorder.finish(worker).await?;
    eprintln!("Terraria traffic: {seen:?}");
    eprintln!(
        "Observer: {} objects, {:?}",
        objects.len(),
        objects
            .iter()
            .take(6)
            .map(|row| &row.name)
            .collect::<Vec<_>>()
    );
    result??;
    for name in [
        "PLAYER_INFO",
        "WORLD_DATA",
        "TILE_SECTION",
        "INITIAL_SPAWN",
        "FINISHED_CONNECTING_TO_SERVER",
    ] {
        ensure!(seen.contains_key(name), "Missing {name}");
    }
    ensure!(
        first_world
            .as_ref()
            .is_some_and(|p| p.field_bits("world_name").is_some())
    );
    #[cfg(all(feature = "recording", feature = "replay"))]
    {
        let (packets, _) = replay(path).await?;
        for original in first_world.iter().chain(first_npc.iter()) {
            let restored = packets
                .iter()
                .find(|p| p.metadata.packet_name == original.metadata.packet_name)
                .unwrap();
            assert_eq!(restored.content.json, original.content.json);
            for field in original.metadata.offsets_info.keys() {
                assert_eq!(restored.field_bits(field), original.field_bits(field));
            }
        }
    }
    Ok(())
}

// Run the actual TCP transport against a minimal, deterministic server. No Steam
// installation, world file or external network is needed for this test.
mod loopback {
    use super::*;
    use flate2::{Compression, write::DeflateEncoder};
    use std::io::Write;
    use tentacli::plugins::games::terraria::opcodes::Opcode;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    fn frame(id: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = u16::try_from(body.len() + 3)
            .unwrap()
            .to_le_bytes()
            .to_vec();
        bytes.push(id);
        bytes.extend_from_slice(body);
        bytes
    }

    async fn receive(socket: &mut TcpStream, expected: u8) -> Result<Vec<u8>> {
        let size = socket.read_u16_le().await?;
        ensure!(size >= 3);
        assert_eq!(socket.read_u8().await?, expected);
        let mut body = vec![0; usize::from(size) - 3];
        socket.read_exact(&mut body).await?;
        Ok(body)
    }

    fn world(id: u8) -> Vec<u8> {
        let mut body = 0i32.to_le_bytes().to_vec();
        body.extend([1, 0]); // Day, full moon
        for field in [4200i16, 1200, 2100, 300, 330, 480] {
            body.extend(field.to_le_bytes());
        }
        body.extend(42i32.to_le_bytes());
        body.extend(b"\x05Grove");
        body.push(0); // Classic
        body.extend([id; 16]); // UniqueId distinguishes worlds with identical names
        body.extend([0; 8 + 1 + 16]); // Generator, moon and backgrounds
        body.extend([0; 4 + 1 + 32 + 13 + 4]); // Wind, clouds, tree and cave styles, rain
        body.extend([0; 11 + 2 + 14]); // World flags, dial cooldowns and seven ore IDs
        body.extend([0; 1 + 8 + 4]); // Invasion, lobby and sandstorm
        body.push(1); // One extra team spawn precedes the dungeon coordinates
        for tile in [100i16, 200, 350, 400] {
            body.extend(tile.to_le_bytes());
        }
        frame(Opcode::WORLD_DATA, &body)
    }

    fn section() -> Result<Vec<u8>> {
        let mut data = 2100i32.to_le_bytes().to_vec();
        data.extend(300i32.to_le_bytes());
        data.extend(2u16.to_le_bytes());
        data.extend(1u16.to_le_bytes());
        data.extend([0x40, 1]); // Two empty tiles encoded as one run
        data.extend(1u16.to_le_bytes()); // One named chest in slot 5
        for field in [5i16, 2100, 300] {
            data.extend(field.to_le_bytes());
        }
        data.extend(b"\x04Loot");
        data.extend([0; 4]); // No signs or tile entities
        let mut deflate = DeflateEncoder::new(Vec::new(), Compression::fast());
        deflate.write_all(&data)?;
        Ok(frame(Opcode::TILE_SECTION, &deflate.finish()?))
    }

    async fn join(socket: &mut TcpStream) -> Result<()> {
        assert_eq!(receive(socket, Opcode::HELLO).await?, b"\x0bTerraria329");
        // Exercise both split length prefixes and multiple frames per write.
        let request = frame(Opcode::REQUEST_PASSWORD, &[]);
        socket.write_all(&request[..1]).await?;
        socket.write_all(&request[1..]).await?;
        assert_eq!(
            receive(socket, Opcode::SEND_PASSWORD).await?,
            b"\x0btest-secret"
        );
        socket
            .write_all(&frame(Opcode::PLAYER_INFO, &[3, 0]))
            .await?;
        let identity = receive(socket, Opcode::SYNC_PLAYER).await?;
        assert_eq!(identity[0], 3);
        assert_eq!(&identity[8..17], b"\x08Tentacli");
        assert_eq!(
            receive(socket, Opcode::PLAYER_LIFE).await?,
            [3, 100, 0, 100, 0]
        );
        assert!(
            receive(socket, Opcode::REQUEST_WORLD_DATA)
                .await?
                .is_empty()
        );
        socket.write_all(&world(1)).await?;
        assert_eq!(
            receive(socket, Opcode::SPAWN_TILE_DATA).await?,
            [255, 255, 255, 255, 255, 255, 255, 255, 0]
        );
        // A second WorldData must not queue a second section request.
        socket
            .write_all(&[world(1), section()?, frame(Opcode::INITIAL_SPAWN, &[])].concat())
            .await?;
        let spawn = receive(socket, Opcode::PLAYER_SPAWN).await?;
        assert_eq!((spawn[0], spawn[14]), (3, 1));
        socket
            .write_all(
                &[
                    frame(Opcode::FINISHED_CONNECTING_TO_SERVER, &[]),
                    frame(Opcode::SYNC_CHEST_SIZE, &[5, 0, 40, 0]),
                    // Slot 2: three torches (ItemID 8), no prefix.
                    frame(Opcode::SYNC_CHEST_ITEM, &[5, 0, 2, 3, 0, 0, 8, 0]),
                    frame(Opcode::PLAYER_ACTIVE, &[7, 1]),
                ]
                .concat(),
            )
            .await?;
        Ok(())
    }

    async fn until(client: &mut Client, name: &str) -> Result<Vec<Packet>> {
        let mut packets = vec![];
        loop {
            let batch = client.batch().await?;
            let found = batch.iter().any(|p| p.metadata.packet_name == name);
            packets.extend(batch);
            if found {
                return Ok(packets);
            }
        }
    }

    #[tokio::test]
    async fn terraria_tcp_session_and_world_change() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        // A nondefault port must pass through the same TOML parser as a live profile.
        let config: Config = ConfigParser::parse_from_string(format!(
            "[connection]\nhost = \"{}\"\nname = \"Tentacli\"\npassword = \"test-secret\"",
            listener.local_addr()?
        ))?;
        let ctx = CtxMap::new();
        #[cfg(feature = "recording")]
        let mut ctx = ctx;
        #[cfg(feature = "recording")]
        let dir = tempfile::tempdir()?;
        #[cfg(feature = "recording")]
        let path = dir.path().join("terraria.ten");
        #[cfg(feature = "recording")]
        let (recorder, worker) = {
            use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
            let pair = Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
            ctx.insert(pair.0.clone());
            pair
        };
        let mut client = Client::start(config, ctx)?;
        let (mut socket, _) = timeout(Duration::from_secs(5), listener.accept()).await??;
        timeout(Duration::from_secs(5), join(&mut socket)).await??;
        let mut packets = until(&mut client, "PLAYER_ACTIVE").await?;
        let password = packets
            .iter()
            .find(|p| p.metadata.packet_name == "SEND_PASSWORD")
            .unwrap();
        assert!(password.content.body.is_empty() && password.content.encoded_body.is_none());
        assert!(password.content.json.contains("<redacted>"));
        let section = packets
            .iter()
            .find(|p| p.metadata.packet_name == "TILE_SECTION")
            .unwrap();
        assert!(section.metadata.decompressed);
        assert_eq!(section.field_bits("chests/0/chest_slot"), Some(128..144));
        let world_packet = packets
            .iter()
            .find(|p| p.metadata.packet_name == "WORLD_DATA")
            .unwrap();
        let decoded: serde_json::Value = serde_json::from_str(&world_packet.content.json)?;
        assert_eq!(decoded["dungeon_x"], 350);
        let source = Processors.object_source().unwrap();
        let initial_id = {
            let ctx = client.context.read().await;
            let rows = (source.list)(&ctx);
            let chest = rows.iter().find(|o| o.name == "Loot").unwrap();
            let card = (source.inspect)(&ctx, chest.id).unwrap();
            assert_eq!(card["inventory"]["2"]["item_name"], "Torch");
            assert_eq!(card["inventory"]["2"]["stack"], 3);
            rows.iter().find(|o| o.kind == "Player").unwrap().id
        };
        // The same name and numeric ID with a different GUID is a different world.
        socket.write_all(&world(2)).await?;
        packets.extend(until(&mut client, "WORLD_DATA").await?);
        assert!((source.list)(&*client.context.read().await).is_empty());
        socket
            .write_all(&frame(Opcode::PLAYER_ACTIVE, &[7, 1]))
            .await?;
        packets.extend(until(&mut client, "PLAYER_ACTIVE").await?);
        let reassigned = (source.list)(&*client.context.read().await)[0].id;
        assert_ne!(initial_id, reassigned);

        // A TCP close triggers another login. The old pin must stay detached
        // even after slot 7 is used again in the original world.
        drop(socket);
        loop {
            let event = timeout(Duration::from_secs(5), client.events.recv()).await??;
            if event
                .outputs
                .iter()
                .any(|o| matches!(o, HandlerOutput::Disconnected { retry: Some(_), .. }))
            {
                break;
            }
        }
        assert!((source.list)(&*client.context.read().await).is_empty());
        let (mut second, _) = timeout(Duration::from_secs(6), listener.accept()).await??;
        timeout(Duration::from_secs(5), join(&mut second)).await??;
        packets.extend(until(&mut client, "PLAYER_ACTIVE").await?);
        {
            let ctx = client.context.read().await;
            assert!((source.inspect)(&ctx, initial_id).is_none());
            assert!((source.inspect)(&ctx, reassigned).is_none());
            assert!((source.list)(&ctx).iter().any(|o| o.kind == "Player"));
        }
        client.stop().await?;
        #[cfg(feature = "recording")]
        {
            use tentacli::plugins::utils::session;
            recorder.finish(worker).await?;
            let mut reader = session::ten::Reader::open(std::fs::File::open(&path)?)?;
            let mut incoming = vec![];
            let mut begins = 0;
            for index in 0..reader.index().len() {
                for record in reader.read_block(index)?.records() {
                    assert!(!record.data.windows(11).any(|s| s == b"test-secret"));
                    if record.tag == session::BEGIN {
                        begins += 1;
                    }
                    if record.tag == session::INCOMING {
                        incoming.push(session::decode_incoming(record.data)?.metadata.packet_name);
                    }
                }
            }
            assert_eq!(begins, 2);
            assert_eq!(incoming.first().map(String::as_str), Some("PLAYER_INFO"));
            assert!(incoming.iter().any(|name| name == "TILE_SECTION"));
            #[cfg(feature = "replay")]
            {
                let (restored, _offline) = replay(path).await?;
                #[cfg(feature = "tui")]
                {
                    // Keep the last snapshot for inspection after --fast,
                    // including only the second login and its current slots.
                    let ctx = _offline.read().await;
                    assert!((source.inspect)(&ctx, initial_id).is_none());
                    assert!((source.inspect)(&ctx, reassigned).is_none());
                    let objects = (source.list)(&ctx);
                    assert!(objects.iter().any(|o| o.kind == "Player"));
                    assert!(objects.iter().any(|o| o.name == "Loot"));
                }
                let restored: Vec<_> = restored
                    .iter()
                    .filter(|p| p.metadata.packet_type == PacketType::Incoming)
                    .collect();
                let originals: Vec<_> = packets
                    .iter()
                    .filter(|p| {
                        p.metadata.packet_type == PacketType::Incoming
                            && p.metadata.packet_name != "REQUEST_PASSWORD"
                    })
                    .collect();
                assert_eq!(restored.len(), originals.len());
                for (packet, live) in restored.into_iter().zip(originals) {
                    assert_eq!(packet.metadata.packet_name, live.metadata.packet_name);
                    assert_eq!(packet.content.body, live.content.body);
                    assert_eq!(packet.content.json, live.content.json);
                    for field in live.metadata.offsets_info.keys() {
                        assert_eq!(packet.field_bits(field), live.field_bits(field));
                    }
                }
            }
        }
        Ok(())
    }
}
