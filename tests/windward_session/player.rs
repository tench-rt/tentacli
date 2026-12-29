use super::*;
use serde_json::Value;

// WWServer adds the creator and UID and consumes the lifetime byte. Never
// invent an object locally from the client's own request.
fn confirmation(request: &[u8], uid: u32) -> Vec<u8> {
    assert_eq!(&request[..3], &[0xff, 0xff, 2]);
    let mut body = 2i32.to_le_bytes().to_vec();
    body.extend(&request[..2]);
    body.extend(uid.to_le_bytes());
    body.extend(&request[3..]);
    wire::frame(Opcode::RESPONSE_CREATE, &body)
}

async fn waiting_for_spawn(socket: &mut TcpStream, host: i32) -> Result<()> {
    use opcodes::Method;
    use wire::*;
    handshake(socket, false).await?;
    let mut level = Vec::new();
    text(&mut level, "3. Procedural");
    let ready_zone = frame(Opcode::FORWARD_TO_ALL_SAVED, &remote(2, Method::READY, 0));
    let snapshot = [
        frame(Opcode::RESPONSE_LEAVE_CHANNEL, &[]),
        roster(1075),
        frame(Opcode::RESPONSE_SET_HOST, &host.to_le_bytes()),
        frame(Opcode::RESPONSE_LOAD_LEVEL, &level),
        player(1, "Harbor"),
        town(81, "Northport"),
    ]
    .concat();
    socket.write_all(&snapshot).await?;
    // The local host receives saved terrain. A remote host can signal that
    // terrain generation has finished only after the join.
    let joined = frame(Opcode::RESPONSE_JOIN_CHANNEL, &[1]);
    if host == 2 {
        socket.write_all(&ready_zone).await?;
        socket.write_all(&joined).await?;
    } else {
        socket.write_all(&joined).await?;
        socket.write_all(&ready_zone).await?;
    }
    socket.write_all(&ready_zone).await?;

    let profile = read(socket, Opcode::SYNC_PLAYER_DATA).await?;
    assert_eq!(&profile[..4], &2i32.to_le_bytes());
    assert!(profile.windows(6).any(|s| s == b"\x05Sloop"));
    assert!(profile.windows(10).any(|s| s == b"\x09123456789"));
    let create = read(socket, Opcode::REQUEST_CREATE).await?;
    let avatar_reply = confirmation(&create, 0xa2b3c4);
    assert_eq!(avatar_reply, avatar(0xa2b3c4, 2));
    socket.write_all(&avatar_reply).await?;
    let waiting = read(socket, Opcode::FORWARD_TO_OTHERS_SAVED).await?;
    assert_eq!(waiting, &ready(0xa2b3c4, true)[5..]);
    Ok(())
}

async fn play(socket: &mut TcpStream, host: i32) -> Result<()> {
    use wire::*;
    waiting_for_spawn(socket, host).await?;
    let (pos, yaw) = if host == 2 {
        // A size-three dock faces west. Its spawn child is 7 units out.
        ([-16f32, 0., 18.], 180f32)
    } else {
        // Other senders, a different avatar and an invalid coordinate
        // cannot authorize creation. A duplicate grant must be harmless.
        for grant in [
            respawn(3, 0xa2b3c4, -4.),
            respawn(host, 0xa2b3c5, -8.),
            respawn(host, 0xa2b3c4, f32::NAN),
            respawn(host, 0xa2b3c4, 12.5),
            respawn(host, 0xa2b3c4, 13.5),
        ] {
            socket.write_all(&grant).await?;
        }
        ([12.5, 0., -24.25], 72.5)
    };
    let done = read(socket, Opcode::FORWARD_TO_OTHERS_SAVED).await?;
    assert_eq!(done, &ready(0xa2b3c4, false)[5..]);
    let ship_request = read(socket, Opcode::REQUEST_CREATE).await?;
    let mut expected = vec![0xff, 0xff, 2];
    text(&mut expected, "Ships/Sloop");
    expected.extend([22, 3, 9]); // RCC 22, three arguments, Vector3.
    for coordinate in pos {
        expected.extend(coordinate.to_le_bytes());
    }
    expected.push(6);
    expected.extend(yaw.to_le_bytes());
    expected.push(4);
    expected.extend(1i32.to_le_bytes()); // Northport's faction.
    assert_eq!(ship_request, expected);
    socket.write_all(&confirmation(&ship_request, 97)).await?;
    Ok(())
}

#[tokio::test]
async fn windward_player_uses_the_local_dock_or_one_directed_host_grant() -> Result<()> {
    for host in [1, 2] {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("player.ten");
        let mut client = Observer::connect(
            listener.local_addr()?.port(),
            Some(1075),
            &path,
            Mode::Player,
        )?;
        let (mut socket, _) = timeout(Duration::from_secs(6), listener.accept()).await??;
        timeout(Duration::from_secs(8), async {
            tokio::try_join!(play(&mut socket, host), joined_ship(&mut client, 1075))
        })
        .await??;
        let seen = client.stop().await?;
        check_player_recording(&seen, &path, 1).await?;
    }
    Ok(())
}

// TUI playback retains the last frame for Object Observer after disconnect.
#[cfg(feature = "tui")]
#[tokio::test]
async fn windward_replay_restores_spectator_after_host_transfer() -> Result<()> {
    use wire::*;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("host-transfer.ten");
    let mut client = Observer::connect(
        listener.local_addr()?.port(),
        Some(1075),
        &path,
        Mode::Player,
    )?;
    let (mut socket, _) = timeout(Duration::from_secs(6), listener.accept()).await??;
    timeout(Duration::from_secs(8), waiting_for_spawn(&mut socket, 1)).await??;
    client.enter_zone(1075).await?;
    client.until(Opcode::RESPONSE_CREATE).await?;
    let source = Processors.object_source().unwrap();
    let captain = |ctx: &CtxMap| {
        let player = (source.list)(ctx)
            .into_iter()
            .find(|row| row.kind == "Player" && row.name == "Tentacli")
            .unwrap();
        (source.inspect)(ctx, player.id).unwrap()
    };
    assert_eq!(captain(&*client.ctx.read().await)["observer"], false);

    // The only dock changes hands before the former host leaves. WWServer
    // forwards our replacement profile to peers only, with no local echo.
    socket.write_all(&ownership(81, 3)).await?;
    socket
        .write_all(&frame(Opcode::RESPONSE_SET_HOST, &2i32.to_le_bytes()))
        .await?;
    client.until(Opcode::RESPONSE_SET_HOST).await?;
    let cancelled = timeout(
        Duration::from_secs(6),
        read(&mut socket, Opcode::FORWARD_TO_OTHERS_SAVED),
    )
    .await??;
    assert_eq!(cancelled, &ready(0xa2b3c4, false)[5..]);
    let profile = timeout(
        Duration::from_secs(6),
        read(&mut socket, Opcode::SYNC_PLAYER_DATA),
    )
    .await??;
    assert_eq!(profile, &spectator(2, true)[5..]);
    let live = captain(&*client.ctx.read().await);
    assert_eq!(live["observer"], true);
    assert!(live["ship"].is_null());
    client.stop().await?;

    let context = Arc::default();
    let played = replay_into(&path, Arc::clone(&context)).await?;
    let profiles = played.iter().filter(|p| {
        p.metadata.packet_type == PacketType::Outgoing
            && matches!(
                p.metadata.opcode,
                PacketOpcode::U8(Opcode::SYNC_PLAYER_DATA)
            )
    });
    assert_eq!(profiles.count(), 2);
    assert_eq!(captain(&*context.read().await), live);
    Ok(())
}

async fn joined_ship(client: &mut Observer, zone: i32) -> Result<(u64, u64)> {
    client.enter_zone(zone).await?;
    let source = Processors.object_source().unwrap();
    // The channel snapshot precedes the join confirmation. Only the server
    // can allocate UIDs for the two local objects after that boundary.
    for expected in ["Player", "Ship"] {
        client.until(Opcode::RESPONSE_CREATE).await?;
        let p = client.seen.last().unwrap();
        let data: Value = serde_json::from_str(&p.content.json)?;
        ensure!(
            data["kind"] == expected && data["local"] == true,
            "expected {expected}, got {data}"
        );
        assert_eq!(data["name"], "Tentacli");
    }
    let ctx = client.ctx.read().await;
    let rows = (source.list)(&ctx);
    let local = |kind: &str| {
        rows.iter()
            .find(|r| r.kind == kind && r.name == "Tentacli")
            .unwrap()
    };
    let player = local("Player");
    let ship = local("Ship");
    let captain = (source.inspect)(&ctx, player.id).unwrap();
    let vessel = (source.inspect)(&ctx, ship.id).unwrap();
    assert_eq!(captain["observer"], false);
    assert_eq!(captain["prefab"], "Prefabs/Player");
    assert_eq!(captain["player_id"], vessel["owner_id"]);
    assert_eq!(vessel["prefab"], "Ships/Sloop");
    assert_ne!(captain["uid"], vessel["uid"]);
    assert!(ship.position.unwrap().iter().all(|v| v.is_finite()));
    assert!(vessel["faction_id"].as_i64().is_some_and(|id| id > 0));
    println!(
        "player {} avatar {} ship {} faction {} at {:?}, yaw {}",
        captain["player_id"],
        captain["uid"],
        vessel["uid"],
        vessel["faction_id"],
        ship.position.unwrap(),
        vessel["yaw"]
    );
    Ok((player.id, ship.id))
}

async fn check_player_recording(live: &[Packet], path: &Path, sessions: usize) -> Result<()> {
    let played = replay(path).await?;
    assert!(incoming(live).eq(incoming(&played)));
    let creates: Vec<_> = played
        .iter()
        .filter(|p| {
            p.metadata.packet_type == PacketType::Outgoing
                && matches!(p.metadata.opcode, PacketOpcode::U8(Opcode::REQUEST_CREATE))
        })
        .collect();
    assert_eq!(creates.len(), sessions * 2);
    for pair in creates.as_chunks::<2>().0 {
        for (request, prefab) in pair.iter().zip(["Prefabs/Player", "Ships/Sloop"]) {
            let row: Value = serde_json::from_str(&request.content.json)?;
            assert_eq!(row["lifetime"], 2);
            assert_eq!(row["prefab"], prefab);
            assert_eq!(request.field_bits("lifetime"), Some(16..24));
        }
        // The RCC count and Vector3 type tag precede the x coordinate.
        let ship = pair[1];
        let start = 3 + 1 + "Ships/Sloop".len() + 2 + 1;
        assert_eq!(
            ship.field_bits("arguments/position/0"),
            Some(start * 8..(start + 4) * 8)
        );
        let faction = ship.content.body.len() - 4;
        assert_eq!(
            ship.field_bits("arguments/faction_id"),
            Some(faction * 8..(faction + 4) * 8)
        );
    }
    let events = Processors.activity_source().unwrap();
    let spawned = played
        .iter()
        .flat_map(|packet| events(packet).events)
        .filter(|event| event.kind == "SPAWN" && event.text.contains("Tentacli"))
        .count();
    assert_eq!(spawned, sessions * 2);
    Ok(())
}

#[tokio::test]
#[ignore = "requires a local WWServer with a saved procedural zone and available starter dock"]
async fn windward_local_player() -> Result<()> {
    let port = std::env::var("WINDWARD_TEST_PORT")
        .unwrap_or_else(|_| "5127".into())
        .parse()?;
    let zone = std::env::var("WINDWARD_TEST_ZONE")?.parse()?;
    let dir = tempfile::tempdir()?;
    let path = std::env::var_os("WINDWARD_TEST_RECORDING")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.path().join("player.ten"));
    let mut client = Observer::connect(port, Some(zone), &path, Mode::Player)?;
    let result = timeout(Duration::from_secs(16), async {
        let first = joined_ship(&mut client, zone).await?;
        client.reconnect().await?;
        let second = joined_ship(&mut client, zone).await?;
        assert_ne!(first.0, second.0);
        assert_ne!(first.1, second.1);
        let source = Processors.object_source().unwrap();
        assert!((source.inspect)(&*client.ctx.read().await, first.1).is_none());
        Ok::<(), anyhow::Error>(())
    })
    .await;
    let seen = client.stop().await?;
    if !matches!(result, Ok(Ok(()))) {
        for p in seen.iter().rev().take(6) {
            println!(
                "{:?} {} {}",
                p.metadata.packet_type,
                p.metadata.packet_name,
                p.content.json.chars().take(240).collect::<String>()
            );
        }
    }
    result??;
    check_player_recording(&seen, &path, 2).await
}
