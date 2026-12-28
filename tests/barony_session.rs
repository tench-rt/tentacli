#![cfg(feature = "barony")]

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use tentacli::client::prelude::*;
use tentacli::plugins::games::barony::{BaronyPlugin, Processors, config::Config};
use tokio::net::UdpSocket;
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

#[test]
fn barony_registry_covers_all_game_and_lobby_tags_in_v5_0_2() {
    use std::collections::BTreeSet;
    use tentacli::plugins::games::barony::opcodes::Opcode;

    let expected: BTreeSet<_> = include_str!("fixtures/barony/v5.0.2-opcodes.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(str::split_whitespace)
        .collect();
    let actual: BTreeSet<_> = Opcode::ALL.iter().copied().collect();
    assert_eq!(expected.len(), 214);
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), Opcode::ALL.len(), "duplicate opcode");
}

async fn recv(host: &UdpSocket) -> Result<(Vec<u8>, SocketAddr)> {
    let mut buffer = [0; 256];
    let (len, peer) = timeout(Duration::from_secs(3), host.recv_from(&mut buffer)).await??;
    Ok((buffer[..len].to_vec(), peer))
}

async fn join(host: &UdpSocket, slot: u8, seen: &mut HashSet<(u8, u32)>) -> Result<SocketAddr> {
    let (request, peer) = recv(host).await?;
    ensure!(request.starts_with(b"JOIN") && request.len() == 69);
    // The observer must also accept the same host sequence after reconnecting.
    let sequence = 7_u32;
    let host_slot = 0;
    let mut hello = b"SAFE".to_vec();
    hello.push(host_slot);
    hello.extend(sequence.to_be_bytes());
    hello.extend_from_slice(b"HELO");
    hello.extend(u32::from(slot).to_be_bytes());
    hello.resize(9 + 8 + 4 * 38, 0); // SAFE header, HELO header and four lobby records.
    host.send_to(&hello, peer).await?;
    let (ack, from) = recv(host).await?;
    assert_eq!(from, peer);
    assert_eq!(&ack[..4], b"GOTP");
    assert_eq!(ack[4], 0); // The client has not applied the slot assignment yet.
    assert_eq!(&ack[5..], &sequence.to_be_bytes());
    let mut previous: Option<u32> = None;
    for name in [b"REDY", b"KPAL"] {
        let (packet, sender) = recv(host).await?;
        assert_eq!(sender, peer);
        assert_eq!(&packet[..4], b"SAFE");
        assert_eq!(packet[4], slot);
        let number = u32::from_be_bytes(packet[5..9].try_into()?);
        // Barony v5.0.2 handleSafePacket() drops duplicates by slot and
        // sequence before the lobby sees REDY, even on a new UDP port.
        assert!(
            seen.insert((slot, number)),
            "host dropped duplicate {} for slot {slot} sequence {number}",
            std::str::from_utf8(name)?
        );
        if let Some(last) = previous {
            assert_eq!(number, last.wrapping_add(1));
        }
        previous = Some(number);
        assert_eq!(&packet[9..13], name);
        assert_eq!(packet[13], slot);
        if name == b"REDY" {
            assert_eq!(&packet[14..], &[1], "the assigned slot must be ready");
        }
        let mut ack = b"GOTP".to_vec();
        ack.push(host_slot);
        ack.extend_from_slice(&packet[5..9]);
        host.send_to(&ack, peer).await?;
    }
    Ok(peer)
}

async fn farewell(host: &UdpSocket, peer: SocketAddr, slot: u8) -> Result<()> {
    let (packet, from) = recv(host).await?;
    assert_eq!(from, peer);
    assert_eq!(&packet[..4], b"SAFE");
    assert_eq!(packet[4], slot);
    assert_eq!(&packet[9..13], b"DISC");
    assert_eq!(packet[13], slot);
    Ok(())
}

async fn received(
    events: &mut async_broadcast::Receiver<OrderedOutput>,
    name: &str,
) -> Result<Packet> {
    timeout(Duration::from_secs(3), async {
        loop {
            let output = events.recv().await?;
            for item in output.outputs.iter() {
                if let HandlerOutput::Packets(batch) = item
                    && let Some(packet) = batch.iter().find(|p| p.metadata.packet_name == name)
                {
                    return Ok(packet.clone());
                }
            }
        }
    })
    .await?
}

fn check_door(packet: &Packet) {
    let source = Processors.activity_source().unwrap();
    let activity = source(packet);
    assert_eq!(activity.events.len(), 1);
    let event = &activity.events[0];
    assert_eq!(event.objects, [42]);
    // Filter doors together with other fixtures. Keep the specific type in Activity.
    assert_eq!(event.object_types.as_ref(), ["GameObject"]);
    assert!(event.text.contains("Door #42"));
    assert_eq!(event.kind, "APPEARED");
    assert_eq!(event.path, "uid");
    assert_eq!(packet.field_bits(&event.path), Some(0..32));
}

#[tokio::test]
async fn barony_reconnect_accepts_new_hello_and_sends_fresh_ready_for_reused_slot() -> Result<()> {
    let host = UdpSocket::bind("127.0.0.1:0").await?;
    let mut config: Config =
        toml::from_str(include_str!("../src/plugins/games/barony/connection.toml"))?;
    config.connection.host = host.local_addr()?.to_string();
    let plugin = Arc::new(BaronyPlugin::new(config));
    let (commands, rx) = mpsc::channel(16);
    let (packets, queue) = mpsc::channel(16);
    let (output, mut events) = async_broadcast::broadcast(128);
    let shutdown = CancellationToken::new();
    let context = Arc::new(RwLock::new(CtxMap::default()));
    #[cfg(feature = "recording")]
    let (recorder, worker, dir) = {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("barony.ten");
        let (recorder, worker) = Recorder::start(Settings::default(), Some(RecordTo(Some(path))))?;
        context.write().await.insert(recorder.clone());
        (recorder, worker, dir)
    };
    let task = plugin.connect(
        rx,
        commands.clone(),
        packets,
        queue,
        output,
        shutdown.clone(),
        context.clone(),
    );
    let mut seen = HashSet::new();
    let first = join(&host, 1, &mut seen).await?;
    let objects = Processors.object_source().unwrap();
    let mut door = b"ENTU".to_vec();
    door.extend(42_u32.to_be_bytes());
    door.extend(2_u16.to_be_bytes()); // Door sprite.
    door.extend((8_i16 * 32).to_be_bytes()); // X in 1/32 world units.
    door.resize(47, 0); // Rest of the v5.0.2 transform, flags and server tick.
    host.send_to(&door, first).await?;
    let update = received(&mut events, "ENTU").await?;
    check_door(&update);
    let row = (objects.inspect)(&*context.read().await, 42).unwrap();
    assert_eq!(row["object_group"], "GameObject");
    assert_eq!(row["object_type"], "Door");
    assert_eq!(row["x"], 8.0);
    commands.send(Echo::Reconnect).await?;
    farewell(&host, first, 1).await?;
    let second = join(&host, 1, &mut seen).await?;
    assert!((objects.list)(&*context.read().await).is_empty());
    commands.send(Echo::Reconnect).await?;
    farewell(&host, second, 1).await?;
    let third = join(&host, 2, &mut seen).await?;
    shutdown.cancel();
    farewell(&host, third, 2).await?;
    timeout(Duration::from_secs(3), task).await???;
    #[cfg(feature = "recording")]
    {
        use tentacli::plugins::utils::session;
        recorder.finish(worker).await?;
        let path = dir.path().join("barony.ten");
        let mut file = session::ten::Reader::open(std::fs::File::open(&path)?)?;
        let mut boundaries = Vec::new();
        for index in 0..file.index().len() {
            for record in file.read_block(index)?.records() {
                if matches!(record.tag, session::BEGIN | session::END) {
                    boundaries.push(record.tag);
                }
            }
        }
        assert_eq!(boundaries, [session::BEGIN, session::END].repeat(3));
        #[cfg(feature = "replay")]
        check_replay(path).await?;
    }
    Ok(())
}

#[cfg(all(feature = "recording", feature = "replay"))]
async fn check_replay(path: std::path::PathBuf) -> Result<()> {
    use tentacli::plugins::utils::replay::{Input, Replay};
    let (tx, mut rx) = async_broadcast::broadcast(64);
    let mut ctx = CtxMap::new();
    ctx.insert(Input {
        path: Some(path),
        realtime: Some(false),
    });
    let tasks = Replay.get_tasks(
        rx.clone(),
        Arc::default(),
        CancellationToken::new(),
        Arc::new(RwLock::new(ctx)),
    )?;
    drop(tx);
    let mut slots = Vec::new();
    let mut doors = 0;
    while let Ok(event) = timeout(Duration::from_secs(5), rx.recv()).await? {
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => {
                    for packet in batch {
                        if packet.metadata.packet_name == "ENTU" {
                            check_door(packet);
                            doors += 1;
                        }
                        if packet.metadata.packet_name == "SAFE/HELO" {
                            let json: serde_json::Value =
                                serde_json::from_str(&packet.content.json)?;
                            slots.push(json["packet"]["player"].as_u64());
                            // SAFE's sender and sequence occupy five bytes in the body.
                            // The two four-byte tags live only in packet metadata.
                            assert_eq!(packet.field_bits("packet/player"), Some(40..72));
                            assert_eq!(packet.content.body.len(), 5 + 4 + 4 * 38);
                            assert_eq!(packet.metadata.packet_size, 9 + 8 + 4 * 38);
                            assert!(json.get("opcode").is_none());
                            assert!(json["packet"].get("opcode").is_none());
                            assert!(json["packet"]["opcode_meaning"].is_string());
                            assert_eq!(packet.field_bits("packet/opcode_meaning"), None);
                        }
                    }
                }
                HandlerOutput::Messages(ms) => {
                    assert!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}");
                }
                _ => {}
            }
        }
    }
    for task in tasks {
        task.await??;
    }
    assert_eq!(slots, [Some(1), Some(1), Some(2)]);
    assert_eq!(doors, 1);
    Ok(())
}
