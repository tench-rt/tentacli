#![cfg(all(feature = "windward", feature = "recording", feature = "replay"))]

use anyhow::{Result, ensure};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tentacli::client::prelude::*;
use tentacli::plugins::games::windward::{
    Processors, WindwardPlugin,
    config::{Config, Connection, Mode},
    opcodes::{self, Opcode},
};
use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings, Worker};
use tentacli::plugins::utils::replay::{Input, Replay};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

fn collect(output: &OrderedOutput, packets: &mut Vec<Packet>) -> Result<()> {
    for item in output.outputs.iter() {
        match item {
            HandlerOutput::Packets(batch) => packets.extend_from_slice(batch),
            HandlerOutput::Messages(ms) => {
                ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}");
            }
            _ => {}
        }
    }
    Ok(())
}

async fn replay(path: &Path) -> Result<Vec<Packet>> {
    replay_into(path, Arc::default()).await
}

async fn replay_into(path: &Path, context: Arc<RwLock<CtxMap>>) -> Result<Vec<Packet>> {
    let (output, mut rx) = async_broadcast::broadcast(2048);
    let cancel = CancellationToken::new();
    context.write().await.insert(Input {
        path: Some(path.to_owned()),
        realtime: Some(false),
    });
    let tasks = Replay.get_tasks(rx.clone(), Arc::default(), cancel, context)?;
    drop(output);
    let mut packets = Vec::new();
    while let Ok(out) = timeout(Duration::from_secs(10), rx.recv()).await? {
        collect(&out, &mut packets)?;
    }
    for task in tasks {
        task.await??;
    }
    Ok(packets)
}

#[path = "../src/plugins/games/windward/fixtures.rs"]
mod wire;

#[path = "windward_session/player.rs"]
mod player;

struct Observer {
    ctx: Arc<RwLock<CtxMap>>,
    events: async_broadcast::Receiver<OrderedOutput>,
    commands: mpsc::Sender<Echo>,
    seen: Vec<Packet>,
    cancel: CancellationToken,
    task: Task,
    recorder: Arc<Recorder>,
    worker: Worker,
}

impl Observer {
    fn start(port: u16, zone: Option<i32>, path: &Path) -> Result<Self> {
        Self::connect(port, zone, path, Mode::Spectator)
    }

    fn connect(port: u16, zone: Option<i32>, path: &Path, mode: Mode) -> Result<Self> {
        let config = Config {
            connection: Connection {
                host: format!("127.0.0.1:{port}"),
                name: "Tentacli".into(),
                zone,
                mode,
                faction: 1,
            },
        };
        let plugin = Arc::new(WindwardPlugin::new(config)?);
        let mut ctx = CtxMap::new();
        let (recorder, worker) =
            Recorder::start(Settings::default(), Some(RecordTo(Some(path.to_owned()))))?;
        ctx.insert(recorder.clone());
        let ctx = Arc::new(RwLock::new(ctx));
        let cancel = CancellationToken::new();
        let (output, events) = async_broadcast::broadcast(2048);
        let (commands, rx) = mpsc::channel(16);
        let (packets, queue) = mpsc::channel(16);
        let task = plugin.connect(
            rx,
            commands.clone(),
            packets,
            queue,
            output,
            cancel.clone(),
            ctx.clone(),
        );
        Ok(Self {
            ctx,
            events,
            commands,
            seen: Vec::new(),
            cancel,
            task,
            recorder,
            worker,
        })
    }

    async fn until(&mut self, expected: u8) -> Result<()> {
        loop {
            let event = timeout(Duration::from_secs(8), self.events.recv()).await??;
            let previous = self.seen.len();
            collect(&event, &mut self.seen)?;
            for out in event.outputs.iter() {
                if let HandlerOutput::Requests(requests) = out
                    && let [Request::InitChoice(items, _)] = requests.as_slice()
                {
                    // Automatic selection for the loopback test only. The
                    // protected and full channels must not appear as options.
                    assert_eq!(items.iter().count(), 2);
                    assert!(items.get(0).unwrap().contains("1075"));
                    self.commands.send(Echo::Choose(vec![0])).await?;
                }
                if let HandlerOutput::Disconnected { reason, .. } = out {
                    anyhow::bail!("Windward disconnected before opcode {expected}: {reason:?}");
                }
            }
            if self.seen[previous..].iter().any(|p| {
                p.metadata.packet_type == PacketType::Incoming
                    && matches!(p.metadata.opcode,PacketOpcode::U8(id) if id==expected)
            }) {
                return Ok(());
            }
        }
    }

    async fn stop(self) -> Result<Vec<Packet>> {
        self.cancel.cancel();
        timeout(Duration::from_secs(4), self.task).await???;
        self.recorder.finish(self.worker).await?;
        assert!((Processors.object_source().unwrap().list)(&*self.ctx.read().await).is_empty());
        Ok(self.seen)
    }

    async fn enter_zone(&mut self, zone: i32) -> Result<()> {
        loop {
            self.until(Opcode::RESPONSE_JOIN_CHANNEL).await?;
            let packet = self.seen.last().unwrap();
            let row: serde_json::Value = serde_json::from_str(&packet.content.json)?;
            if row["channel_id"] == zone {
                ensure!(row["success"] == 1, "Join rejected: {row}");
                return Ok(());
            }
        }
    }

    async fn reconnect(&mut self) -> Result<()> {
        self.commands.send(Echo::Reconnect).await?;
        loop {
            let out = self.events.recv().await?;
            collect(&out, &mut self.seen)?;
            if out.outputs.iter().any(|o| {
                matches!(
                    o,
                    HandlerOutput::Disconnected {
                        reason: DisconnectReason::Requested,
                        retry: Some(_)
                    }
                )
            }) {
                return Ok(());
            }
        }
    }
}

fn incoming(packets: &[Packet]) -> impl Iterator<Item = (&str, &str, &[u8])> {
    packets
        .iter()
        .filter(|p| p.metadata.packet_type == PacketType::Incoming)
        .map(|p| {
            (
                p.metadata.packet_name.as_str(),
                p.content.json.as_str(),
                p.content.body.as_slice(),
            )
        })
}

// A second loopback connection changes only its own player profile, just
// like MyPlayer.isObserver followed by Sync. Neither peer creates a ship.
async fn switch_peer_mode(observer: &mut Observer, port: u16, zone: i32) -> Result<()> {
    let mut peer = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut hello = Vec::new();
    wire::profile(&mut hello, 12, "Lookout", false);
    peer.write_all(&wire::frame(Opcode::REQUEST_ID, &hello))
        .await?;
    let response = read(&mut peer, Opcode::RESPONSE_ID).await?;
    ensure!(response.len() >= 8, "Loopback peer login failed");
    let player_id = i32::from_le_bytes(response[4..8].try_into()?);
    let mut alias = Vec::new();
    wire::text(&mut alias, "Lookout");
    peer.write_all(&wire::frame(Opcode::REQUEST_SET_ALIAS, &alias))
        .await?;
    let mut join = zone.to_le_bytes().to_vec();
    wire::text(&mut join, "");
    wire::text(&mut join, "3. Procedural");
    join.push(1);
    join.extend(128u16.to_le_bytes());
    peer.write_all(&wire::frame(Opcode::REQUEST_JOIN_CHANNEL, &join))
        .await?;
    observer.until(Opcode::RESPONSE_PLAYER_JOINED).await?;
    let source = Processors.object_source().unwrap();
    let rows = (source.list)(&*observer.ctx.read().await);
    let player = rows
        .iter()
        .find(|r| r.kind == "Player" && r.name == "Lookout")
        .ok_or_else(|| anyhow::anyhow!("Missing loopback peer"))?;
    for enabled in [true, false] {
        peer.write_all(&wire::spectator(player_id, enabled)).await?;
        observer.until(Opcode::SYNC_PLAYER_DATA).await?;
        let card = (source.inspect)(&*observer.ctx.read().await, player.id).unwrap();
        assert_eq!(card["player_id"], player_id);
        assert_eq!(card["observer"], enabled);
    }
    drop(peer);
    observer.until(Opcode::RESPONSE_PLAYER_LEFT).await?;
    assert!((source.inspect)(&*observer.ctx.read().await, player.id).is_none());
    Ok(())
}

#[tokio::test]
#[ignore = "requires a local Windward WWServer with a saved procedural zone"]
async fn windward_local_observer() -> Result<()> {
    let port = std::env::var("WINDWARD_TEST_PORT")
        .unwrap_or_else(|_| "5127".into())
        .parse()?;
    let zone = std::env::var("WINDWARD_TEST_ZONE")?.parse()?;
    let dir = tempfile::tempdir()?;
    let path = std::env::var_os("WINDWARD_TEST_RECORDING")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.path().join("live.ten"));
    let mut observer = Observer::start(port, Some(zone), &path)?;
    let source = Processors.object_source().unwrap();
    let result = timeout(Duration::from_secs(30), async {
        observer.enter_zone(zone).await?;
        let first = (source.list)(&*observer.ctx.read().await);
        ensure!(
            first.iter().any(|r| r.kind == "Ship"),
            "No ships in the saved zone"
        );
        switch_peer_mode(&mut observer, port, zone).await?;
        observer.reconnect().await?;
        observer.enter_zone(zone).await?;
        let ctx = observer.ctx.read().await;
        // Server-side UIDs survive a reconnect to a persistent zone.
        // Every old observer selection must still expire.
        for object in first {
            ensure!(
                (source.inspect)(&ctx, object.id).is_none(),
                "Retained {}",
                object.name
            );
        }
        Ok::<_, anyhow::Error>((source.list)(&ctx))
    })
    .await;
    let seen = observer.stop().await?;
    let objects = result??;
    eprintln!("{} live packets, {} objects", seen.len(), objects.len());
    for object in &objects {
        eprintln!("{} {} {:?}", object.kind, object.name, object.position);
    }
    assert!(
        objects
            .iter()
            .any(|r| r.kind == "Town" && r.position.is_some())
    );
    assert!(
        objects
            .iter()
            .any(|r| r.kind == "Ship" && r.position.is_some())
    );
    assert!(objects.iter().all(|r| !r.name.trim().is_empty()));
    assert!(
        seen.iter()
            .all(|p| !matches!(p.metadata.opcode, PacketOpcode::U8(Opcode::REQUEST_CREATE)))
    );
    let played = replay(&path).await?;
    assert!(incoming(&seen).eq(incoming(&played)));
    let activity = Processors.activity_source().unwrap();
    let switches = played
        .iter()
        .flat_map(|p| activity(p).events)
        .filter(|event| event.kind == "SPECTATOR")
        .collect::<Vec<_>>();
    assert_eq!(switches.len(), 2);
    assert_eq!(switches[0].objects, switches[1].objects);
    assert_eq!(switches[0].path, "data/children/0/value");
    assert_eq!(
        played
            .iter()
            .filter(|p| matches!(p.metadata.opcode, PacketOpcode::U8(Opcode::RESPONSE_ID)))
            .count(),
        2
    );
    Ok(())
}

async fn read(socket: &mut TcpStream, opcode: u8) -> Result<Vec<u8>> {
    let len = socket.read_u32_le().await?;
    ensure!((1..=512).contains(&len));
    assert_eq!(socket.read_u8().await?, opcode);
    let mut body = vec![0; len as usize - 1];
    socket.read_exact(&mut body).await?;
    Ok(body)
}

fn directory() -> Vec<u8> {
    // The map uses the original build marker. Only one procedural channel
    // remains after filtering a password-protected one and a full one.
    let mut body = 4i32.to_le_bytes().to_vec();
    for (id, online, protected) in [
        (10000i32, 1u16, 1),
        (1075, 1, 0),
        (1076, 1, 1),
        (1077, 128, 0),
    ] {
        body.extend(id.to_le_bytes());
        body.extend(online.to_le_bytes());
        body.extend(128u16.to_le_bytes());
        body.extend([protected, 1]);
        wire::text(
            &mut body,
            if id == 10000 {
                "2. WorldGen"
            } else {
                "3. Procedural"
            },
        );
        wire::text(&mut body, "0400000|0|0|256|0|0");
    }
    wire::frame(Opcode::RESPONSE_CHANNEL_LIST, &body)
}

async fn handshake(socket: &mut TcpStream, is_spectator: bool) -> Result<()> {
    use wire::*;
    let hello = read(socket, Opcode::REQUEST_ID).await?;
    let mut expected = Vec::new();
    profile(&mut expected, 12, "Tentacli", is_spectator);
    assert_eq!(hello, expected);
    let mut response = 12i32.to_le_bytes().to_vec();
    response.extend(2i32.to_le_bytes()); // ID assigned to Tentacli.
    response.extend(63800000000000i64.to_le_bytes());
    let id = frame(Opcode::RESPONSE_ID, &response);
    // Split a length prefix, then deliver the rest of the join as TCP bursts.
    socket.write_all(&id[..2]).await?;
    socket.write_all(&id[2..]).await?;
    assert_eq!(
        read(socket, Opcode::REQUEST_SET_ALIAS).await?,
        b"\x08Tentacli"
    );
    read(socket, Opcode::REQUEST_CHANNEL_LIST).await?;
    socket.write_all(&directory()).await?;
    let map = read(socket, Opcode::REQUEST_JOIN_CHANNEL).await?;
    assert_eq!(map[..4], 10000i32.to_le_bytes());
    assert_eq!(&map[4..12], b"\x071508310");
    let burst = [roster(10000), frame(Opcode::RESPONSE_JOIN_CHANNEL, &[1])].concat();
    socket.write_all(&burst).await?;
    read(socket, Opcode::REQUEST_CHANNEL_LIST).await?;
    socket.write_all(&directory()).await?;
    let zone = read(socket, Opcode::REQUEST_JOIN_CHANNEL).await?;
    assert_eq!(zone[..4], 1075i32.to_le_bytes());
    assert_eq!(zone[4], 0); // No zone password.
    Ok(())
}

async fn login(socket: &mut TcpStream, ship_name: &str) -> Result<()> {
    use wire::*;
    handshake(socket, true).await?;
    let mut level = Vec::new();
    text(&mut level, "3. Procedural");
    let saved = [
        frame(Opcode::RESPONSE_LEAVE_CHANNEL, &[]),
        roster(1075),
        frame(Opcode::RESPONSE_SET_HOST, &1i32.to_le_bytes()),
        frame(Opcode::RESPONSE_LOAD_LEVEL, &level),
        player(1, "Captain"),
        ship(77, 1),
        town(81, "Northport"),
        movement(77, 8., false),
        frame(Opcode::RESPONSE_JOIN_CHANNEL, &[1]),
    ]
    .concat();
    socket.write_all(&saved).await?;
    socket.write_all(&spectator(1, true)).await?;
    socket.write_all(&spectator(1, false)).await?;
    // A saved account report should be visible live but absent from TEN.
    let mut private = remote(77, "SetUserData", 3);
    for field in ["sample-id", "sample-account", "192.0.2.1"] {
        private.push(7);
        text(&mut private, field);
    }
    socket
        .write_all(&frame(Opcode::FORWARD_TO_OTHERS_SAVED, &private))
        .await?;
    socket.write_all(&damage(81, 77)).await?;
    socket.write_all(&health(81, 0.875)).await?;
    socket.write_all(&ownership(81, 3)).await?;
    socket.write_all(&rename(77, ship_name)).await?;
    socket.write_all(&movement(77, 16., true)).await?;
    Ok(())
}

#[tokio::test]
async fn windward_tcp_choice_reconnect_and_ten_replay() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("observer.ten");
    let mut observer = Observer::start(listener.local_addr()?.port(), None, &path)?;
    let source = Processors.object_source().unwrap();
    let mut previous = None;
    for name in ["Dawn", "Dusk"] {
        let (mut socket, _) = timeout(Duration::from_secs(6), listener.accept()).await??;
        assert!((source.list)(&*observer.ctx.read().await).is_empty());
        timeout(Duration::from_secs(8), async {
            tokio::try_join!(
                login(&mut socket, name),
                observer.until(Opcode::FORWARD_TO_PLAYER)
            )
        })
        .await??;
        let objects = (source.list)(&*observer.ctx.read().await);
        let ship = objects.iter().find(|r| r.kind == "Ship").unwrap();
        assert_eq!(ship.name, name);
        assert_eq!(ship.position, Some([16., 0., 24.]));
        let town = objects
            .iter()
            .find(|r| r.name == "Northport" && r.kind == "Town")
            .unwrap();
        let card = (source.inspect)(&*observer.ctx.read().await, town.id).unwrap();
        assert_eq!(card["faction_id"], 3);
        assert_eq!(card["health"], 0.875);
        if let Some(old) = previous {
            assert_ne!(ship.id, old);
            assert!((source.inspect)(&*observer.ctx.read().await, old).is_none());
            socket.write_all(&wire::destroy(&[77, 81])).await?;
            observer.until(Opcode::RESPONSE_DESTROY).await?;
            assert!((source.inspect)(&*observer.ctx.read().await, ship.id).is_none());
            // Keep the connection alive through cancellation to avoid a third attempt.
            let live = observer.stop().await?;
            drop(socket);
            let played = replay(&path).await?;
            let account_reports = incoming(&live)
                .filter(|(_, json, _)| json.contains("sample-account"))
                .count();
            assert_eq!(account_reports, 2);
            assert!(
                incoming(&live)
                    .filter(|(_, json, _)| !json.contains("sample-account"))
                    .eq(incoming(&played))
            );
            assert!(
                !std::fs::read(&path)?
                    .windows(b"sample-account".len())
                    .any(|part| part == b"sample-account")
            );
            assert!(!played.iter().any(|p| matches!(
                p.metadata.opcode,
                PacketOpcode::U8(Opcode::REQUEST_SET_ALIAS)
            )));
            let events = Processors.activity_source().unwrap();
            let activity: Vec<_> = played.iter().flat_map(|p| events(p).events).collect();
            let switches: Vec<_> = activity.iter().filter(|e| e.kind == "SPECTATOR").collect();
            assert_eq!(switches.len(), 4);
            assert_eq!(switches[0].objects, switches[1].objects);
            assert_ne!(switches[0].objects, switches[2].objects);
            let movements: Vec<_> = activity.iter().filter(|e| e.kind == "MOVEMENT").collect();
            assert_eq!(movements.len(), 4);
            assert_eq!(movements[0].objects[0], old);
            assert_eq!(movements[3].objects[0], ship.id);
            let hits: Vec<_> = activity.iter().filter(|e| e.kind == "DAMAGE").collect();
            assert_eq!(hits.len(), 2);
            assert_eq!(hits[0].objects[1], old);
            assert_eq!(hits[1].objects, [town.id, ship.id]);
            assert_eq!(activity.iter().filter(|e| e.kind == "OWNERSHIP").count(), 2);
            return Ok(());
        }
        previous = Some(ship.id);
        drop(socket); // A real TCP close must reset the attempt and prompt again.
        loop {
            let out = timeout(Duration::from_secs(5), observer.events.recv()).await??;
            if out
                .outputs
                .iter()
                .any(|o| matches!(o, HandlerOutput::Disconnected { retry: Some(_), .. }))
            {
                break;
            }
        }
        assert!((source.list)(&*observer.ctx.read().await).is_empty());
    }
    unreachable!()
}
