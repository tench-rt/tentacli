use super::*;
use tentacli::plugins::games::cs16::opcodes::{Client as Clc, Service as Op};
use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
use tokio::net::UdpSocket;

const TEST_PASSWORD: &str = "test-hltv-password";

// GoldSrc COM_Munge2 operates on complete 32-bit words. Use the independent
// per-word masks from ReHLDS common.cpp to frame the test server's messages.
fn datagram(seq: u8, ack: u32, mut commands: Vec<u8>) -> Vec<u8> {
    const TABLE: [u8; 16] = [
        0x05, 0x61, 0x7a, 0xed, 0x1b, 0xca, 0x0d, 0x9b, 0x4a, 0xf1, 0x64, 0xc7, 0xb5, 0x8e, 0xdf,
        0xa0,
    ];
    for (i, word) in commands.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        word.reverse();
        for (j, mask) in [0xa5, 0xa7, 0xaf, 0xbf].into_iter().enumerate() {
            word[j] ^= !(mask | TABLE[(i + j) & 15]);
        }
        word[0] ^= seq;
        word[3] ^= seq;
    }
    let mut wire = (0x80000000 | u32::from(seq)).to_le_bytes().to_vec();
    wire.extend(ack.to_le_bytes());
    wire.extend(commands);
    wire
}

fn start_map(map: &str, name: &str) -> Vec<u8> {
    // The trigger for recording follows another service in this datagram.
    let mut out = vec![Op::SVC_PRINT];
    out.extend(b"Welcome\n\0");
    out.push(Op::SVC_SERVERINFO);
    out.extend(48i32.to_le_bytes());
    out.extend(2i32.to_le_bytes()); // Map generation
    out.extend(1234u32.to_le_bytes());
    out.extend([0; 16]); // Client DLL digest
    out.extend([16, 15, 1]); // Slots, proxy slot and deathmatch
    out.extend(b"cstrike\0Test server\0");
    out.extend(map.as_bytes());
    out.extend([0, 0, 0]); // Map path terminator, empty cycle and no optional digest
    for (number, message) in [(91, "DeathMsg"), (92, "SendAudio"), (93, "TextMsg")] {
        out.extend([Op::SVC_NEWUSERMSG, number, 255]);
        out.extend(message.bytes());
        out.extend(std::iter::repeat_n(0, 16 - message.len()));
    }
    out.extend([Op::SVC_UPDATEUSERINFO, 0]);
    out.extend(11u32.to_le_bytes()); // User ID for player slot one
    out.extend(format!("\\name\\{name}\0").as_bytes());
    out.extend([0; 16]);
    out.extend([Op::SVC_SIGNONNUM, 1]);
    out
}

// A sign-on requests entity updates and a spectator camera. Compare the
// actual UDP payload to ensure no player commands or movement are sent.
async fn spectator_request(server: &UdpSocket) -> Result<()> {
    let mut body = Vec::new();
    // The test combines SVC_SERVERINFO (sendres) and SVC_SIGNONNUM.
    for command in [
        "sendres",
        "sendents",
        "spectate",
        "VModEnable 0",
        "specmode 4",
    ] {
        body.push(Clc::CLC_STRINGCMD);
        body.extend(command.bytes().chain([0]));
    }
    let mut buf = [0u8; 1024];
    timeout(Duration::from_secs(3), async {
        loop {
            let len = server.recv(&mut buf).await?;
            if len > 16 {
                let expected = datagram(buf[0], 0, body);
                assert_eq!(&buf[8..len], &expected[8..]);
                return Ok(());
            }
        }
    })
    .await?
}

fn enemy_spotted() -> Vec<u8> {
    // CBasePlayer::Radio sends a single call as both a pitched sentence
    // and a HUD_PRINTRADIO caption. Player slot one is Nova.
    let audio = b"%!MRAD_ENEMYSPOT\0";
    let mut out = vec![92, (audio.len() + 3) as u8, 1];
    out.extend(audio);
    out.extend(100u16.to_le_bytes());
    let caption = b"1\0#Game_radio\0Nova\0#Enemy_spotted\0";
    out.extend([93, (caption.len() + 1) as u8, 5]);
    out.extend(caption);
    out
}

async fn incoming(client: &mut Client) -> Result<Packet> {
    loop {
        let packet = client.next().await?;
        if matches!(packet.metadata.opcode, PacketOpcode::Text(_)) {
            // The private connection metadata is discarded before broadcast.
            ensure!(packet.content.encoded_body.is_none());
            ensure!(!packet.content.json.contains("\\raw"));
            ensure!(!packet.content.json.contains(TEST_PASSWORD));
            ensure!(!String::from_utf8_lossy(&packet.content.body).contains(TEST_PASSWORD));
        } else if packet.metadata.packet_type == PacketType::Incoming {
            return Ok(packet);
        }
    }
}

#[tokio::test]
async fn cs16_capture_starts_inside_a_datagram_and_replays_both_maps() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("hltv.ten");
    let (recorder, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let mut ctx = CtxMap::new();
    ctx.insert(recorder.clone());
    let server = UdpSocket::bind("127.0.0.1:0").await?;
    let mut client = Client::start(server.local_addr()?.to_string(), TEST_PASSWORD, ctx)?;
    let source = Processors.object_source().unwrap();
    let mut buf = [0u8; 1024];
    let (len, addr) = timeout(Duration::from_secs(5), server.recv_from(&mut buf)).await??;
    assert_eq!(&buf[..len], b"\xff\xff\xff\xffgetchallenge\n");
    server.connect(addr).await?;
    // HLDS prints the unsigned decimal challenge. HLTV returns the same
    // 32 bits as a signed number. Only this UDP exchange carries the password.
    server
        .send(b"\xff\xff\xff\xffA00000000 4294967169 3\n")
        .await?;
    let len = timeout(Duration::from_secs(3), server.recv(&mut buf)).await??;
    assert!(buf[..len].starts_with(b"\xff\xff\xff\xffconnect 48 -127 "));
    let userinfo = String::from_utf8_lossy(&buf[..len]);
    assert!(userinfo.contains("\\*hltv\\1"));
    assert!(userinfo.contains(&format!("\\password\\{TEST_PASSWORD}")));
    server.send(b"\xff\xff\xff\xffB 15 127.0.0.1 0\n").await?;
    let len = timeout(Duration::from_secs(3), server.recv(&mut buf)).await??;
    assert!(len >= 16 && buf[..4] == 0x80000001u32.to_le_bytes());

    // A sequenced preamble before the first serverinfo stays out of TEN.
    server
        .send(&datagram(1, 0x80000001, vec![Op::SVC_NOP]))
        .await?;
    assert_eq!(incoming(&mut client).await?.metadata.packet_name, "SVC_NOP");
    let mut live = vec![];
    server
        .send(&datagram(
            2,
            0x80000002,
            start_map("maps/de_dust2.bsp", "Nova"),
        ))
        .await?;
    live.push(incoming(&mut client).await?);
    let player = (source.list)(&*client.context.read().await).remove(0);
    assert_eq!(player.name, "Nova");
    spectator_request(&server).await?;
    server.send(&datagram(3, 3, enemy_spotted())).await?;
    live.push(incoming(&mut client).await?);
    let mut kill = vec![91, 7, 2, 1, 1];
    kill.extend(b"usp\0");
    let wire = datagram(4, 4, kill);
    server.send(&wire).await?;
    live.push(incoming(&mut client).await?);
    server.send(&wire).await?; // UDP duplicate must never double the kill.
    let mut change = vec![Op::SVC_STUFFTEXT];
    change.extend(b"reconnect\n\0");
    server.send(&datagram(5, 5, change)).await?;
    live.push(incoming(&mut client).await?);
    ensure!((source.list)(&*client.context.read().await).is_empty());
    server
        .send(&datagram(
            6,
            0x80000006,
            start_map("maps/cs_office.bsp", "Terra"),
        ))
        .await?;
    live.push(incoming(&mut client).await?);
    {
        let guard = client.context.read().await;
        assert!((source.inspect)(&guard, player.id).is_none());
        assert_eq!((source.list)(&guard)[0].name, "Terra");
    }
    client.stop().await?;
    recorder.finish(worker).await?;
    assert!(
        !std::fs::read(&path)?
            .windows(TEST_PASSWORD.len())
            .any(|bytes| bytes == TEST_PASSWORD.as_bytes())
    );
    let mut saved = Vec::new();
    visit_replay(path, |packet| {
        saved.push(packet.clone());
        Ok(())
    })
    .await?;
    assert_eq!(saved.len(), live.len());
    for (original, restored) in live.iter().zip(&saved) {
        assert_eq!(original.content.json, restored.content.json);
        assert_eq!(original.content.body, restored.content.body);
    }
    assert_eq!(saved[0].metadata.packet_name, "SVC_SERVERINFO");
    for packet in [&live[1], &saved[1]] {
        let events = Processors.activity_source().unwrap()(packet).events;
        assert_eq!(events.len(), 1);
        let call = &events[0];
        assert_eq!(
            (call.kind, call.text.as_str()),
            ("RADIO", "Enemy spotted — Nova")
        );
        assert!(call.objects.contains(&player.id) && !call.object_only);
        let bits = packet.field_bits(&call.path).unwrap();
        assert_eq!(
            &packet.content.body[bits.start / 8..bits.end / 8],
            b"#Enemy_spotted\0"
        );
    }
    let kill = Processors.activity_source().unwrap()(&saved[2])
        .events
        .remove(0);
    assert!(kill.text.contains("Nova") && kill.objects.contains(&player.id));
    assert_eq!(saved[2].field_bits(&kill.path), Some(72..80));
    Ok(())
}
