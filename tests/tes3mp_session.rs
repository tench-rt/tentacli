#![cfg(all(feature = "tes3mp", feature = "recording"))]

// Loopback peer with no game installation. Exercise the real connect loop,
// private transport queue, capture boundary, reconnect and TEN reader.
use anyhow::{Result, ensure};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tentacli::client::prelude::*;
use tentacli::plugins::games::tes3mp::{
    Processors, Tes3mpPlugin, config::Config, opcodes::Opcode as Op,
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
const MAGIC: [u8; 16] = [
    0, 255, 255, 0, 254, 254, 254, 254, 253, 253, 253, 253, 18, 52, 86, 120,
];

async fn recv(host: &UdpSocket) -> Result<(Vec<u8>, SocketAddr)> {
    let mut data = [0; 1600];
    let (n, peer) = timeout(WAIT, host.recv_from(&mut data)).await??;
    Ok((data[..n].to_vec(), peer))
}

// Ignore ACKs, acknowledge the first new reliable frame and check its ID.
// An unexpected gameplay command must fail this test.
async fn expect(host: &UdpSocket, peer: SocketAddr, opcode: u8) -> Result<Vec<u8>> {
    loop {
        let (data, from) = recv(host).await?;
        assert_eq!(peer, from);
        if data[0] == 0xc0 {
            continue;
        }
        assert_eq!(data[0], 0x84);
        let offset = match data[4] {
            0x40 => 10, // Reliable
            0x60 => 14, // Reliable ordered
            _ => anyhow::bail!("Unexpected CrabNet frame"),
        };
        let mut ack = vec![0xc0, 0, 1, 1];
        ack.extend(&data[1..4]);
        host.send_to(&ack, peer).await?;
        let body = &data[offset..];
        assert_eq!(body[0], opcode);
        return Ok(body.to_vec());
    }
}

async fn send(host: &UdpSocket, peer: SocketAddr, number: u8, body: &[u8]) -> Result<()> {
    let mut data = vec![0x84, number, 0, 0, 0x40];
    data.extend(((body.len() * 8) as u16).to_be_bytes());
    data.extend([number, 0, 0]);
    data.extend(body);
    host.send_to(&data, peer).await?;
    Ok(())
}

async fn join(host: &UdpSocket) -> Result<SocketAddr> {
    let (start, peer) = recv(host).await?;
    assert_eq!(start[0], 5);
    assert_eq!(&start[1..17], &MAGIC);
    assert_eq!(start[17], 7); // CrabNet protocol version
    let mut reply = vec![6];
    reply.extend(MAGIC);
    reply.extend(321u64.to_be_bytes()); // Server GUID
    reply.push(0); // Default non-secured CrabNet transport
    reply.extend(1200u16.to_be_bytes());
    host.send_to(&reply, peer).await?;

    let (open, from) = recv(host).await?;
    assert_eq!(peer, from);
    assert_eq!(open[0], 7);
    let guid = &open[26..34];
    reply.truncate(25);
    reply[0] = 8;
    reply.extend([4, 128, 255, 255, 254]); // Complemented 127.0.0.1
    reply.extend(peer.port().to_be_bytes());
    reply.extend(1200u16.to_be_bytes());
    reply.push(0);
    host.send_to(&reply, peer).await?;
    let request = expect(host, peer, 9).await?;
    assert_eq!(&request[1..9], guid);
    assert_eq!(
        &request[18..],
        b"0.8.11068954091c54d0596037c4fb54d2812313b7582a1"
    );

    // External address, index, ten LAN addresses and two 64-bit clocks.
    let mut accepted = vec![16, 4];
    accepted.resize(96, 0);
    send(host, peer, 0, &accepted).await?;
    expect(host, peer, 19).await?;
    let files = expect(host, peer, Op::ID_GAME_PREINIT).await?;
    assert_eq!(&files[9..13], &1u32.to_be_bytes());
    assert_eq!(&files[23..32], b"local.esm");
    assert_eq!(&files[32..], &crc32fast::hash(b"test data").to_be_bytes());

    let mut ok = vec![Op::ID_GAME_PREINIT];
    ok.extend(u64::MAX.to_be_bytes());
    ok.extend(0u32.to_be_bytes()); // No mismatched content
    send(host, peer, 1, &ok).await?;
    let mut challenge = vec![Op::ID_SYSTEM_HANDSHAKE];
    challenge.extend(guid);
    send(host, peer, 2, &challenge).await?;
    for op in [
        Op::ID_SYSTEM_HANDSHAKE,
        Op::ID_PLAYER_BASEINFO,
        Op::ID_LOADED,
    ] {
        assert_eq!(&expect(host, peer, op).await?[1..9], guid);
    }
    // A request for base info confirms that the server accepted the join.
    // RequestData alone must never create a visible player.
    challenge[0] = Op::ID_PLAYER_BASEINFO;
    send(host, peer, 3, &challenge).await?;
    Ok(peer)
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
    assert_eq!(packet.metadata.packet_size, packet.content.body.len() + 1);
    let value: serde_json::Value = serde_json::from_str(&packet.content.json)?;
    assert!(value.get("opcode").is_none());
    let mut activity = (Processors.activity_source().unwrap())(packet);
    assert_eq!(activity.events.len(), 1);
    let row = activity.events.pop().unwrap();
    assert_eq!(packet.field_bits(&row.path), Some(64..96));
    Ok((row.text, row.path, row.objects))
}

#[tokio::test]
async fn tes3mp_reconnect_clears_world_and_replay_preserves_observations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("local.esm"), b"test data")?;
    let host = UdpSocket::bind("127.0.0.1:0").await?;
    let mut cfg: Config =
        toml::from_str(include_str!("../src/plugins/games/tes3mp/connection.toml"))?;
    cfg.connection.host = host.local_addr()?.to_string();
    cfg.connection.data_dir = dir.path().to_owned();
    cfg.connection.content = vec!["local.esm".into()];
    let path = dir.path().join("tes3mp.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let (commands, rx) = mpsc::channel(16);
    let (packets, queue) = mpsc::channel(16);
    let (output, mut events) = async_broadcast::broadcast(128);
    let shutdown = CancellationToken::new();
    let ctx = Arc::new(RwLock::new(CtxMap::default()));
    ctx.write().await.insert(recorder.clone());
    let plugin = Arc::new(Tes3mpPlugin::new(cfg));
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
    for (attempt, level) in [7i32, 12].into_iter().enumerate() {
        let peer = join(&host).await?;
        received(&mut events, "ID_PLAYER_BASEINFO").await?;
        assert!((source.list)(&*ctx.read().await).is_empty());
        let mut update = vec![Op::ID_PLAYER_LEVEL];
        update.extend(42u64.to_be_bytes());
        update.extend(level.to_be_bytes());
        update.extend(2i32.to_be_bytes()); // Progress towards the next level
        send(&host, peer, 4, &update).await?;
        let packet = received(&mut events, "ID_PLAYER_LEVEL").await?;
        assert_eq!(packet.content.body, &update[1..]);
        let observed = event(&packet)?;
        assert_eq!(observed.1, "level");
        assert_eq!(observed.2, [42]);
        live.push(observed);
        assert_eq!(
            (source.inspect)(&*ctx.read().await, 42).unwrap()["level"],
            level
        );
        if attempt == 0 {
            commands.send(Echo::Reconnect).await?;
        } else {
            shutdown.cancel();
        }
        expect(&host, peer, Op::ID_DISCONNECTION_NOTIFICATION).await?;
    }
    timeout(WAIT, task).await???;
    recorder.finish(worker).await?;
    let mut reader = session::ten::Reader::open(std::fs::File::open(&path)?)?;
    let mut boundaries = vec![];
    for block in 0..reader.index().len() {
        for record in reader.read_block(block)?.records() {
            match record.tag {
                session::BEGIN | session::END => boundaries.push(record.tag),
                session::INCOMING => {}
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
            let packet = received(&mut rx, "ID_PLAYER_LEVEL").await?;
            assert_eq!(event(&packet)?, expected);
        }
        for task in tasks {
            timeout(WAIT, task).await???;
        }
    }
    Ok(())
}
