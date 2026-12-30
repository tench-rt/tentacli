#![cfg(all(feature = "necesse", feature = "recording"))]

// Loopback peer with no game installation. Exercise the real connect loop,
// private transport queue, capture boundary, reconnect and TEN reader.
use anyhow::{Result, ensure};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tentacli::client::prelude::*;
use tentacli::plugins::games::necesse::{
    NecessePlugin, Processors, config::Config, opcodes::Opcode as Op,
};
use tentacli::plugins::utils::{
    recording::{RecordTo, Recorder, Settings},
    session,
};
use tokio::net::UdpSocket;
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(5);

const SESSION: u64 = 0x65fe_12dd_8877_6611;
const AUTH: u64 = 0x1234_5678_fedc_ba98;

fn string(buf: &mut Vec<u8>, s: &str) {
    buf.extend((s.encode_utf16().count() as u16).to_be_bytes());
    buf.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
}

fn content(buf: &mut Vec<u8>, data: &[u8]) {
    buf.extend((data.len() as u32).to_be_bytes());
    buf.extend(data);
}

async fn recv(host: &UdpSocket) -> Result<(SocketAddr, u16, Vec<u8>)> {
    let mut buffer = [0; 1025];
    let (n, peer) = timeout(WAIT, host.recv_from(&mut buffer)).await??;
    ensure!(
        n >= 3 && buffer[0] == 0,
        "Expected a short vanilla datagram"
    );
    let op = u16::from_be_bytes([buffer[1], buffer[2]]);
    Ok((peer, op, buffer[3..n].to_vec()))
}

async fn expect(host: &UdpSocket, peer: SocketAddr, opcode: u16) -> Result<Vec<u8>> {
    let (from, op, data) = recv(host).await?;
    assert_eq!(peer, from);
    assert_eq!(op, opcode, "unexpected observer request");
    Ok(data)
}

async fn send(host: &UdpSocket, peer: SocketAddr, opcode: u16, body: &[u8]) -> Result<()> {
    let mut frame = vec![0];
    frame.extend(opcode.to_be_bytes());
    frame.extend(body);
    host.send_to(&frame, peer).await?;
    Ok(())
}

fn approval(fresh: bool) -> Vec<u8> {
    let mut v = SESSION.to_be_bytes().to_vec();
    v.extend([0, 1]); // one available slot, assigned to the observer
    v.extend(91i64.to_be_bytes());
    v.extend([if fresh { 2 } else { 0 }, 0]); // optional appearance and permission
    content(&mut v, &[0]); // seasonal flags
    content(&mut v, &[0; 25]); // WorldSettings with two interleaved flag bytes
    v
}

fn level() -> Vec<u8> {
    let mut v = vec![0, 0, 0]; // level type and non-island flag
    string(&mut v, "surface");
    v.extend([0; 10]); // unbounded dimensions, no death locations
    content(&mut v, &[0; 5]); // biome, cave and weather flags
    v.extend([0; 2]); // no bundled regions
    v
}

fn player() -> Vec<u8> {
    let mut v = vec![0];
    v.extend(AUTH.to_be_bytes());
    v.extend(42i32.to_be_bytes());
    v.push(0); // level, PvP, death, spawn and invincibility share a flag byte
    string(&mut v, "surface");
    v.extend((-1i16).to_be_bytes());
    string(&mut v, "Tentacli");
    let mut body = Vec::new();
    for n in [0i32, 100, 100] {
        body.extend(n.to_be_bytes());
    }
    body.push(0); // alive
    body.extend([0; 16]); // maximum and current resilience and timestamp
    for f in [-1f32, 32., 0., 0.] {
        body.extend(f.to_be_bytes());
    }
    body.extend((-1i16).to_be_bytes()); // no movement program
    body.extend([0; 11]); // player movement tail and flag continuation
    body.extend([0; 9]); // flags, last combat time, no mana or summon target
    body.extend([0; 2]); // no buffs
    body.extend([0; 8]); // teleport sequence, selected slot, six appearance indices
    // The drag slot reserves a flag byte, also used by the four main
    // slots even though the main size comes after that byte.
    body.extend([0, 1, 0b00010000, 0, 4]);
    body.extend(108i16.to_be_bytes()); // coin
    body.extend(42i32.to_be_bytes());
    content(&mut body, &[0; 2]); // empty attributes
    body.extend(1u16.to_be_bytes()); // one equipment set
    body.extend([0; 16]); // four empty inventories and proxy lists
    body.extend([0; 7]); // active set, trash, cloud and party
    body.extend(1.25f32.to_be_bytes());
    body.extend([0; 16]); // eight health upgrade counters
    content(&mut v, &body);
    let mut relationship = vec![3]; // relationship with another player
    relationship.extend(AUTH.to_be_bytes());
    content(&mut v, &relationship);
    content(&mut v, &[0; 5]); // slot and DLC count
    v
}

async fn join(host: &UdpSocket, fresh: bool) -> Result<(SocketAddr, Vec<u8>)> {
    let (peer, op, hello) = recv(host).await?;
    assert_eq!(op, Op::CONNECT_REQUEST);
    assert_eq!(&hello[8..12], &[0; 4]);
    let mut version = Vec::new();
    string(&mut version, "1.4.1");
    assert_eq!(&hello[16..16 + version.len()], version);
    send(host, peer, Op::CONNECT_APPROVED, &approval(fresh)).await?;
    for request in [0, 2] {
        assert_eq!(expect(host, peer, Op::REQUEST_PACKET).await?, [request]);
    }
    if fresh {
        let look = expect(host, peer, Op::PLAYER_APPEARANCE).await?;
        let mut name = Vec::new();
        string(&mut name, "Tentacli");
        assert!(look.ends_with(&name));
    }
    assert_eq!(expect(host, peer, Op::REQUEST_PACKET).await?, [1]);
    assert_eq!(expect(host, peer, Op::REQUEST_PLAYER_DATA).await?, [0]);
    send(host, peer, Op::REQUEST_SESSION, &[]).await?;
    assert_eq!(
        expect(host, peer, Op::UPDATE_SESSION).await?,
        SESSION.to_be_bytes()
    );
    // Both replies are independent UDP datagrams.
    if fresh {
        send(host, peer, Op::LEVEL_DATA, &level()).await?;
        send(host, peer, Op::PLAYER_GENERAL, &player()).await?;
    } else {
        send(host, peer, Op::PLAYER_GENERAL, &player()).await?;
        send(host, peer, Op::LEVEL_DATA, &level()).await?;
    }
    // X is one pixel west of the origin, hence region -1 rather than 0.
    for x in -3i32..=1 {
        for y in -2i32..=2 {
            let region = expect(host, peer, Op::REQUEST_REGION_DATA).await?;
            assert_eq!(&region[4..8], x.to_be_bytes());
            assert_eq!(&region[8..12], y.to_be_bytes());
        }
    }
    assert_eq!(
        &expect(host, peer, Op::SPAWN_PLAYER).await?[2..],
        &level()[3..19]
    );
    send(host, peer, Op::SPAWN_PLAYER_RECEIPT, &[0]).await?;
    send(host, peer, Op::PING, &22i32.to_be_bytes()).await?;
    assert_eq!(expect(host, peer, Op::PING).await?, 22i32.to_be_bytes());
    Ok((peer, hello[..8].to_vec()))
}

async fn received(
    events: &mut async_broadcast::Receiver<OrderedOutput>,
    name: &str,
) -> Result<Packet> {
    timeout(WAIT, async {
        loop {
            for output in events.recv().await?.outputs.iter() {
                match output {
                    HandlerOutput::Packets(batch) => {
                        if let Some(p) = batch.iter().find(|p| p.metadata.packet_name == name) {
                            return Ok(p.clone());
                        }
                    }
                    HandlerOutput::Messages(ms) => {
                        ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                    }
                    _ => {}
                }
            }
        }
    })
    .await?
}

fn event(packet: &Packet) -> Result<(String, String, Vec<u64>)> {
    assert_eq!(packet.metadata.packet_size, packet.content.body.len() + 2);
    let value: serde_json::Value = serde_json::from_str(&packet.content.json)?;
    assert!(value.get("opcode").is_none());
    let mut activity = (Processors.activity_source().unwrap())(packet);
    assert_eq!(activity.events.len(), 1);
    let row = activity.events.pop().unwrap();
    assert_eq!(packet.field_bits(&row.path), Some(40..72));
    Ok((row.text, row.path, row.objects))
}

#[tokio::test]
async fn necesse_reconnect_clears_world_and_replay_preserves_observations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = UdpSocket::bind("127.0.0.1:0").await?;
    let mut cfg: Config =
        toml::from_str(include_str!("../src/plugins/games/necesse/connection.toml"))?;
    cfg.connection.host = host.local_addr()?.to_string();
    cfg.connection.identity_file = Some(dir.path().join("observer.id"));
    let path = dir.path().join("necesse.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let (commands, rx) = mpsc::channel(16);
    let (packets, queue) = mpsc::channel(16);
    let (output, mut events) = async_broadcast::broadcast(128);
    let shutdown = CancellationToken::new();
    let ctx = Arc::new(RwLock::new(CtxMap::default()));
    ctx.write().await.insert(recorder.clone());
    let plugin = Arc::new(NecessePlugin::new(cfg));
    let task = plugin.connect(
        rx,
        commands.clone(),
        packets,
        queue,
        output,
        shutdown.clone(),
        ctx.clone(),
    );
    let source = Processors.object_source().unwrap();
    let mut live = vec![];
    let mut auth = None;
    for (attempt, health) in [34i32, 29].into_iter().enumerate() {
        let (peer, identity) = join(&host, attempt == 0).await?;
        if let Some(previous) = auth.replace(identity.clone()) {
            assert_eq!(previous, identity);
        }
        let general = received(&mut events, "PLAYER_GENERAL").await?;
        assert_eq!(&general.content.body[1..9], &[0; 8]);
        let player: serde_json::Value = serde_json::from_str(&general.content.json)?;
        assert_eq!(player["spawn"]["hunger"], 1.25);
        assert!(player["spawn"].get("remaining_bytes").is_none());
        assert_eq!(player["relationship"]["player_partner"], true);
        let money = general
            .field_bits("spawn/inventory/main/slots/0/amount")
            .unwrap();
        assert_eq!(
            &general.content.body[money.start / 8..money.end / 8],
            42i32.to_be_bytes()
        );
        received(&mut events, "SPAWN_PLAYER_RECEIPT").await?;
        let rows = (source.list)(&*ctx.read().await);
        assert_eq!(rows.len(), 1, "a previous stream has leaked a mob");
        assert_eq!(rows[0].name, "Tentacli");
        let state = (source.inspect)(&*ctx.read().await, rows[0].id).unwrap();
        assert_eq!(state["inventory"]["1"]["slots"]["3"]["amount"], 42);
        let mut delta = vec![0, 0, 1, 0, 3]; // player 0, inventory 1, slot 3
        content(&mut delta, &(-1i16).to_be_bytes());
        send(&host, peer, Op::PLAYER_INVENTORY_SLOT, &delta).await?;
        received(&mut events, "PLAYER_INVENTORY_SLOT").await?;
        let state = (source.inspect)(&*ctx.read().await, rows[0].id).unwrap();
        assert_eq!(state["inventory"]["1"]["slots"], serde_json::json!({}));
        let mut update = (-888i32).to_be_bytes().to_vec();
        update.push(0); // current HP only
        update.extend(health.to_be_bytes());
        send(&host, peer, Op::MOB_HEALTH, &update).await?;
        let packet = received(&mut events, "MOB_HEALTH").await?;
        assert_eq!(packet.content.body, update);
        let observed = event(&packet)?;
        assert_eq!(observed.1, "health");
        let mob = observed.2[0];
        let state = (source.inspect)(&*ctx.read().await, mob).unwrap();
        assert_eq!(state["mob_uid"], -888);
        assert_eq!(state["health"], health);
        live.push(observed);
        if attempt == 0 {
            commands.send(Echo::Reconnect).await?;
        } else {
            shutdown.cancel();
        }
        let goodbye = expect(&host, peer, Op::DISCONNECT).await?;
        assert_eq!(&goodbye[..2], &[0, 13]);
    }
    timeout(WAIT, task).await???;
    assert_ne!(
        live[0].2, live[1].2,
        "a new stream must not silently reuse a pinned ID"
    );
    recorder.finish(worker).await?;
    let mut reader = session::ten::Reader::open(std::fs::File::open(&path)?)?;
    let mut boundaries = vec![];
    for block in 0..reader.index().len() {
        for record in reader.read_block(block)?.records() {
            match record.tag {
                session::BEGIN | session::END => boundaries.push(record.tag),
                session::INCOMING => {
                    let packet = session::decode_incoming(record.data)?;
                    if matches!(
                        packet.metadata.packet_name.as_str(),
                        "CONNECT_APPROVED" | "PLAYER_GENERAL"
                    ) {
                        let offset = usize::from(packet.metadata.packet_name == "PLAYER_GENERAL");
                        assert_eq!(&packet.content.body[offset..offset + 8], &[0; 8]);
                        assert!(
                            !packet
                                .content
                                .body
                                .windows(8)
                                .any(|s| s == AUTH.to_be_bytes())
                        );
                    }
                }
                _ => anyhow::bail!("Private outgoing datagram reached TEN"),
            }
        }
    }
    assert_eq!(boundaries, [session::BEGIN, session::END].repeat(2));
    #[cfg(feature = "replay")]
    {
        use tentacli::plugins::utils::replay::{Input, Replay};
        let (tx, mut rx) = async_broadcast::broadcast(64);
        let mut state = CtxMap::new();
        state.insert(Input {
            path: Some(path),
            realtime: Some(false),
        });
        let tasks = Replay.get_tasks(
            rx.clone(),
            Arc::default(),
            CancellationToken::new(),
            Arc::new(RwLock::new(state)),
        )?;
        drop(tx);
        for expected in live {
            let packet = received(&mut rx, "MOB_HEALTH").await?;
            assert_eq!(event(&packet)?, expected);
        }
        for task in tasks {
            timeout(WAIT, task).await???;
        }
    }
    Ok(())
}
