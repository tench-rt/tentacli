#![cfg(feature = "cs16")]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, ensure};
use serde_json::Value;
use tentacli::client::SharedContext;
use tentacli::client::prelude::*;
use tentacli::plugins::games::cs16::Processors;
use tentacli::plugins::games::cs16::{
    Cs16Plugin,
    config::{Config, Team},
};
use tokio::sync::{RwLock, mpsc};
use tokio::time::{Instant, timeout};
use tokio_util::sync::CancellationToken;

#[cfg(all(feature = "recording", feature = "replay"))]
#[path = "cs16_session/loopback.rs"]
mod loopback;

struct Client {
    context: SharedContext,
    events: async_broadcast::Receiver<OrderedOutput>,
    pending: VecDeque<Packet>,
    #[cfg(all(feature = "recording", feature = "replay"))]
    control: mpsc::Sender<Echo>,
    cancel: CancellationToken,
    task: Task,
}

impl Client {
    #[cfg(all(feature = "recording", feature = "replay"))]
    fn start(host: String, password: &str, ctx: CtxMap) -> Result<Self> {
        Self::start_as(host, password, ctx, Team::Spectator)
    }

    fn start_as(host: String, password: &str, ctx: CtxMap, team: Team) -> Result<Self> {
        let mut cfg: Config =
            toml::from_str(include_str!("../src/plugins/games/cs16/connection.toml"))?;
        cfg.connection.host = host;
        cfg.connection.password = password.into();
        cfg.connection.team = team;
        let context = Arc::new(RwLock::new(ctx));
        let cancel = CancellationToken::new();
        let (output, events) = async_broadcast::broadcast(1024);
        let (tx, rx) = mpsc::channel(16);
        let (packets, queue) = mpsc::channel(16);
        let task = Arc::new(Cs16Plugin::new(cfg)?).connect(
            rx,
            tx.clone(),
            packets,
            queue,
            output,
            cancel.clone(),
            context.clone(),
        );
        Ok(Self {
            context,
            events,
            pending: VecDeque::new(),
            #[cfg(all(feature = "recording", feature = "replay"))]
            control: tx,
            cancel,
            task,
        })
    }

    async fn next(&mut self) -> Result<Packet> {
        loop {
            if let Some(packet) = self.pending.pop_front() {
                return Ok(packet);
            }
            let event = timeout(Duration::from_secs(8), self.events.recv()).await??;
            for out in event.outputs.iter() {
                match out {
                    HandlerOutput::Packets(batch) => self.pending.extend(batch.iter().cloned()),
                    HandlerOutput::Messages(ms) => {
                        ensure!(!ms.iter().any(|m| m.msg_type == MsgType::Error), "{ms:?}")
                    }
                    HandlerOutput::Disconnected {
                        reason: DisconnectReason::Requested,
                        retry: Some(_),
                        ..
                    } => {}
                    HandlerOutput::Disconnected { reason, .. } => {
                        anyhow::bail!("CS 1.6 disconnected: {reason:?}")
                    }
                    _ => {}
                }
            }
        }
    }

    async fn stop(self) -> Result<()> {
        self.cancel.cancel();
        timeout(Duration::from_secs(3), self.task).await???;
        drop(self.context);
        Ok(())
    }
}

#[cfg(all(feature = "recording", feature = "replay"))]
async fn visit_replay(
    path: std::path::PathBuf,
    mut visit: impl FnMut(&Packet) -> Result<()>,
) -> Result<()> {
    use tentacli::plugins::utils::replay::{Input, Replay};
    let (output, mut rx) = async_broadcast::broadcast(1024);
    let cancel = CancellationToken::new();
    let mut ctx = CtxMap::new();
    ctx.insert(Input {
        path: Some(path),
        realtime: Some(false),
    });
    let context = Arc::new(RwLock::new(ctx));
    let tasks = Replay.get_tasks(rx.clone(), Arc::default(), cancel, context.clone())?;
    drop(output);
    loop {
        let event = match timeout(Duration::from_secs(15), rx.recv()).await? {
            Ok(event) => event,
            Err(async_broadcast::RecvError::Closed) => break,
            Err(error) => return Err(error.into()),
        };
        for out in event.outputs.iter() {
            match out {
                HandlerOutput::Packets(batch) => {
                    for packet in batch {
                        if packet.metadata.packet_type == PacketType::Incoming {
                            visit(packet)?;
                        }
                    }
                }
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
    let source = Processors.object_source().unwrap();
    let guard = context.read().await;
    let objects = (source.list)(&guard);
    let mut kinds = std::collections::BTreeMap::new();
    let mut examples = std::collections::BTreeSet::new();
    for object in &objects {
        let card = (source.inspect)(&guard, object.id).unwrap();
        assert_eq!(card["object_type"], object.kind);
        assert_eq!(card["name"], object.name);
        *kinds.entry(object.kind).or_insert(0) += 1;
        if examples.insert(object.kind) && card.get("model").is_some() && object.kind != "Player" {
            eprintln!(
                "Replay {} {} model={} status={} physics={} collision={} class={} position={:?}",
                object.kind,
                object.name,
                card["model"],
                card["status"],
                card["physics"],
                card["collision"],
                card["map_class"],
                object.position
            );
        }
    }
    let mut links = 0;
    for objective in objects.iter().filter(|o| o.kind == "Objective") {
        let card = (source.inspect)(&guard, objective.id).unwrap();
        if let Some(id) = card["entity_object_id"].as_u64() {
            let entity = objects.iter().find(|o| o.id == id).unwrap();
            assert_eq!(entity.position, objective.position);
            assert_eq!(entity.kind, "Hostage");
            assert_eq!(
                (source.inspect)(&guard, id).unwrap()["hostage_object_id"],
                objective.id
            );
            links += 1;
        }
    }
    eprintln!(
        "Replay final objects {} {kinds:?}, linked hostages {links}",
        objects.len()
    );
    Ok(())
}

// Keep only a fixed-size digest per datagram during a live match. Sorting
// paths makes the comparison independent of the two decoders' hash map order.
#[cfg(all(feature = "recording", feature = "replay"))]
fn observation(packet: &Packet) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut digest = DefaultHasher::new();
    format!("{:?}", packet.metadata.opcode).hash(&mut digest);
    packet.metadata.packet_name.hash(&mut digest);
    packet.content.body.hash(&mut digest);
    packet.content.json.hash(&mut digest);
    let mut fields: Vec<_> = packet.metadata.offsets_info.keys().collect();
    fields.sort_unstable();
    for field in fields {
        field.hash(&mut digest);
        packet.field_bits(field).hash(&mut digest);
    }
    digest.finish()
}

#[cfg(all(feature = "recording", feature = "replay"))]
#[tokio::test]
#[ignore = "set CS16_TEST_RECORDING to a captured CS 1.6 match"]
async fn cs16_recorded_match() -> Result<()> {
    let path = std::env::var_os("CS16_TEST_RECORDING").unwrap().into();
    let mut seen = BTreeMap::<String, usize>::new();
    let mut actions = BTreeMap::<&str, usize>::new();
    let mut appeared = BTreeMap::<&str, usize>::new();
    let mut radio = BTreeMap::<String, usize>::new();
    let mut invalid_fields = std::collections::BTreeSet::new();
    let mut maps = vec![];
    let source = Processors.object_source().unwrap();
    let activity = Processors.activity_source().unwrap();
    visit_replay(path, |packet| {
        let value: Value = serde_json::from_str(&packet.content.json)?;
        for field in packet.metadata.offsets_info.keys() {
            let path = format!("/{field}");
            let range = packet.field_bits(field).ok_or_else(|| {
                anyhow::anyhow!(
                    "Invalid field range in {}: {field}",
                    packet.metadata.packet_name
                )
            })?;
            if value.pointer(&path).is_none()
                || range.start >= range.end
                || range.end > packet.content.body.len() * 8
            {
                invalid_fields.insert(
                    field
                        .split('/')
                        .filter(|s| s.parse::<usize>().is_err())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
        for item in value["commands"].as_array().unwrap() {
            let (name, row) = item.as_object().unwrap().iter().next().unwrap();
            *seen.entry(name.clone()).or_default() += 1;
            ensure!(
                row.get("decode_error").is_none(),
                "Failed to decode {name}: {}",
                row["decode_error"]
            );
            if name == "SVC_SERVERINFO" {
                maps.push(row["level"].clone());
            }
            // Record only engine keys here, not player names or chat text.
            if let Some(token) = row["sentence"]
                .as_str()
                .filter(|s| s.starts_with("%!MRAD_"))
                .or_else(|| row["token"].as_str().filter(|s| s.starts_with('#')))
                .or_else(|| row["sound"].as_str().filter(|s| s.starts_with("radio/")))
                .or_else(|| row["radio"].as_str())
            {
                *radio.entry(format!("{name} {token}")).or_default() += 1;
            }
        }
        for event in activity(packet).events {
            *actions.entry(event.kind).or_default() += 1;
            if event.kind == "APPEARED" {
                for &kind in event.object_types.iter() {
                    *appeared.entry(kind).or_default() += 1;
                }
            }
            ensure!(
                event.objects.iter().all(|id| source.mentions(&value, *id)),
                "Missing participant at {}",
                event.path
            );
            let path = format!("/{}", event.path);
            ensure!(
                value.pointer(&path).is_some(),
                "Missing event target {path}"
            );
            if let Some(bits) = packet.field_bits(&event.path) {
                ensure!(
                    bits.end <= packet.content.body.len() * 8 && bits.start < bits.end,
                    "Invalid bit range at {path}"
                );
            } else {
                ensure!(
                    !matches!(
                        event.kind,
                        "KILL"
                            | "INFECTION"
                            | "RADIO"
                            | "MOVEMENT"
                            | "MAP"
                            | "SCORE"
                            | "APPEARED"
                            | "JOINED"
                    ),
                    "Missing field range at {path}"
                );
            }
        }
        Ok(())
    })
    .await?;
    eprintln!("Replay maps {maps:?}, actions {actions:?}");
    eprintln!("Replay appearances {appeared:?}");
    eprintln!(
        "Replay radio {radio:?}, SendAudio {}, TextMsg {}, SayText {}, calls {}",
        seen.get("SendAudio").copied().unwrap_or_default(),
        seen.get("TextMsg").copied().unwrap_or_default(),
        seen.get("SayText").copied().unwrap_or_default(),
        actions.get("RADIO").copied().unwrap_or_default()
    );
    ensure!(
        invalid_fields.is_empty(),
        "Fields without valid display ranges {invalid_fields:?}"
    );
    let notices = actions.get("KILL").copied().unwrap_or_default()
        + actions.get("INFECTION").copied().unwrap_or_default();
    ensure!(notices == seen.get("DeathMsg").copied().unwrap_or_default());
    ensure!(seen.contains_key("SVC_SPAWNBASELINE") && seen.contains_key("SVC_DELTAPACKETENTITIES"));
    Ok(())
}

// Supply an actual local game server. The first serverinfo may be preceded
// by svc_print in the same datagram. Only complete game messages enter TEN.
#[tokio::test]
#[ignore = "requires a local HLDS or ReHLDS server with CS 1.6 and a free HLTV slot"]
async fn cs16_local_hltv() -> Result<()> {
    exercise_server(Team::Spectator).await
}

#[tokio::test]
#[ignore = "requires a local CS 1.6 HLDS, Steam and a licensed account"]
async fn cs16_local_player() -> Result<()> {
    let team = match std::env::var("CS16_TEST_TEAM")?.as_str() {
        "ct" => Team::Ct,
        "t" => Team::T,
        _ => anyhow::bail!("Select ct or t for this test"),
    };
    exercise_server(team).await
}

async fn exercise_server(team: Team) -> Result<()> {
    let port = std::env::var("CS16_TEST_PORT")
        .unwrap_or("27015".into())
        .parse::<u16>()?;
    let duration = std::env::var("CS16_TEST_SECONDS")
        .unwrap_or("3".into())
        .parse::<u64>()?;
    let expected_maps = std::env::var("CS16_TEST_MAPS")
        .unwrap_or("1".into())
        .parse::<usize>()?;
    let ctx = CtxMap::new();
    #[cfg(feature = "recording")]
    let mut ctx = ctx;
    #[cfg(feature = "recording")]
    let dir = tempfile::tempdir()?;
    #[cfg(feature = "recording")]
    let path = std::env::var_os("CS16_TEST_RECORDING")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.path().join("live.ten"));
    #[cfg(feature = "recording")]
    let (recorder, worker) = {
        use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
        let pair = Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
        ctx.insert(pair.0.clone());
        pair
    };
    let mut client = Client::start_as(format!("127.0.0.1:{port}"), "", ctx, team)?;
    let mut own_slot = None;
    let mut joined = false;
    let mut stationary = 0;
    let mut position = Value::Null;
    let mut seen = BTreeMap::<String, usize>::new();
    #[cfg(all(feature = "recording", feature = "replay"))]
    let mut observations = Vec::new();
    let mut captured = 0;
    let mut maps = Vec::new();
    let mut ready = None;
    let source = Processors.object_source().unwrap();
    let mut verified = 0;
    let mut previous = Vec::new();
    let result = timeout(Duration::from_secs(40 + duration), async {
        loop {
            let packet = client.next().await?;
            if matches!(packet.metadata.opcode, PacketOpcode::Text(_)) {
                ensure!(
                    packet.content.encoded_body.is_none(),
                    "Connection payload exposed to the UI"
                );
                continue;
            }
            if packet.metadata.packet_type == PacketType::Outgoing {
                continue;
            }
            let data: Value = serde_json::from_str(&packet.content.json)?;
            let commands = data["commands"].as_array().unwrap();
            for row in commands {
                let key = row.as_object().unwrap().keys().next().unwrap();
                *seen.entry(key.clone()).or_default() += 1;
                ensure!(
                    row[key].get("decode_error").is_none(),
                    "Failed to decode {key}: {}",
                    row[key]["decode_error"]
                );
                if key == "SVC_SERVERINFO" {
                    maps.push(row[key]["level"].clone());
                    own_slot = row[key]["slot"].as_u64().map(|s| s + 1);
                    joined = false;
                    stationary = 0;
                    position = Value::Null;
                    eprintln!("{team:?} map {} slot {own_slot:?}", row[key]["level"]);
                }
                if team.is_player() {
                    if key == "SVC_RESOURCELIST" {
                        eprintln!(
                            "Server checks {}",
                            row[key]["checks"].as_array().unwrap().len()
                        );
                    }
                    if key == "TeamInfo" && row[key]["player_id"].as_u64() == own_slot {
                        joined =
                            row[key]["team"] == if team == Team::Ct { "CT" } else { "TERRORIST" };
                    }
                }
                if key == "TextMsg"
                    && let Some(token) = row[key]["token"]
                        .as_str()
                        .filter(|v| v.starts_with("#Spec_"))
                {
                    eprintln!("Observer {token}");
                }
                if key == "SpecHealth2" {
                    eprintln!("Observer target {}", row[key]["player_id"]);
                }
                if let Some(call) = row[key]["radio"].as_str() {
                    eprintln!("Radio {call}");
                }
                if key == "SVC_PACKETENTITIES" && verified < maps.len() {
                    ready.get_or_insert_with(Instant::now);
                    let context = client.context.read().await;
                    let objects = (source.list)(&context);
                    ensure!(
                        previous
                            .iter()
                            .all(|&id| (source.inspect)(&context, id).is_none()),
                        "A pin from the previous map still resolves"
                    );
                    previous = objects.iter().map(|o| o.id).collect();
                    let mut counts = BTreeMap::new();
                    for object in &objects {
                        *counts.entry(object.kind).or_insert(0) += 1;
                        let card = (source.inspect)(&context, object.id)
                            .ok_or_else(|| anyhow::anyhow!("Object missing from observer"))?;
                        ensure!(
                            card["object_type"] == object.kind
                                && card["name"] == object.name
                                && card["map"] == *maps.last().unwrap(),
                            "Stale or inconsistent card for {}",
                            object.id
                        );
                    }
                    eprintln!("Object Observer {counts:?}");
                    verified = maps.len();
                }
            }
            if !maps.is_empty() {
                #[cfg(all(feature = "recording", feature = "replay"))]
                observations.push(observation(&packet));
                captured += 1;
            }
            if joined
                && commands
                    .iter()
                    .any(|c| c.get("SVC_DELTAPACKETENTITIES").is_some())
            {
                let context = client.context.read().await;
                let own = (source.list)(&context)
                    .into_iter()
                    .find(|obj| obj.kind == "Player" && Some(obj.id & 0xffff) == own_slot);
                if let Some(card) = own.and_then(|obj| (source.inspect)(&context, obj.id))
                    && card["local_player"] == true
                    && card["hltv"] == false
                    && card["scoreboard"]["dead"] == false
                    && card["position"].is_array()
                {
                    if position != card["position"] {
                        stationary = 0;
                        position = card["position"].clone();
                    }
                    stationary += 1;
                } else {
                    stationary = 0;
                }
            }
            if ready.is_some_and(|t| t.elapsed() >= Duration::from_secs(duration)) {
                break;
            }
        }
        Ok::<(), anyhow::Error>(())
    })
    .await;
    client.stop().await?;
    #[cfg(feature = "recording")]
    recorder.finish(worker).await?;
    eprintln!(
        "CS 1.6 {captured} datagrams, {} maps, {} delta frames",
        maps.len(),
        seen.get("SVC_DELTAPACKETENTITIES")
            .copied()
            .unwrap_or_default()
    );
    result??;
    ensure!(
        !team.is_player() || joined,
        "Server did not confirm the requested team"
    );
    if team.is_player() {
        eprintln!("Player {team:?} stationary for {stationary} updates at {position}");
        ensure!(
            stationary >= 10,
            "No stationary living player after team selection"
        );
    }
    ensure!(
        maps.len() >= expected_maps,
        "Expected to observe {expected_maps} map(s)"
    );
    ensure!(
        verified == maps.len(),
        "Missing a full snapshot after map change"
    );
    for name in [
        "SVC_SERVERINFO",
        "SVC_DELTADESCRIPTION",
        "SVC_RESOURCELIST",
        "SVC_SPAWNBASELINE",
        "SVC_SIGNONNUM",
        "SVC_PACKETENTITIES",
        "SVC_DELTAPACKETENTITIES",
    ] {
        ensure!(seen.contains_key(name), "Missing {name}");
    }
    #[cfg(all(feature = "recording", feature = "replay"))]
    {
        let mut replayed = 0;
        visit_replay(path, |packet| {
            // Cancellation can race with the next receive after the test
            // has stopped listening. Compare the entire observed prefix.
            if let Some(expected) = observations.get(replayed) {
                ensure!(
                    observation(packet) == *expected,
                    "Replay differs at {replayed} {}",
                    packet.metadata.packet_name
                );
            }
            replayed += 1;
            Ok(())
        })
        .await?;
        ensure!(
            replayed >= captured,
            "Only {replayed} of {captured} datagrams recorded"
        );
    }
    Ok(())
}

// A transport reconnect starts a new TEN stream. The same player slot on
// the same map must not revive the pin from the previous UDP connection.
#[cfg(all(feature = "recording", feature = "replay"))]
#[tokio::test]
#[ignore = "requires a local HLDS or ReHLDS server with a free HLTV slot"]
async fn cs16_hlds_reconnect_ten() -> Result<()> {
    use tentacli::plugins::utils::recording::{RecordTo, Recorder, Settings};
    let port = std::env::var("CS16_TEST_PORT")
        .unwrap_or("27015".into())
        .parse::<u16>()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("reconnect.ten");
    let (writer, worker) =
        Recorder::start(Settings::default(), Some(RecordTo(Some(path.clone()))))?;
    let mut ctx = CtxMap::new();
    ctx.insert(writer.clone());
    let mut client = Client::start(format!("127.0.0.1:{port}"), "", ctx)?;
    let source = Processors.object_source().unwrap();
    let mut previous = None;
    let mut expected = VecDeque::new();
    let result = timeout(Duration::from_secs(60), async {
        let mut signons = 0;
        loop {
            let packet = client.next().await?;
            if packet.metadata.packet_type != PacketType::Incoming
                || matches!(packet.metadata.opcode, PacketOpcode::Text(_))
            {
                continue;
            }
            let data: Value = serde_json::from_str(&packet.content.json)?;
            for command in data["commands"].as_array().unwrap() {
                if command.get("SVC_SERVERINFO").is_some() {
                    signons += 1;
                }
                if command.get("SVC_PACKETENTITIES").is_none() || signons <= expected.len() {
                    continue;
                }
                expected.push_back(packet.content.json.clone());
                let context = client.context.read().await;
                let objects = (source.list)(&context);
                ensure!(
                    !objects.is_empty(),
                    "Missing objects on connection {signons}"
                );
                if let Some(first) = previous {
                    ensure!(
                        (source.inspect)(&context, first).is_none(),
                        "Old object survived reconnect"
                    );
                    ensure!(objects.iter().all(|obj| obj.id != first));
                    return Ok::<(), anyhow::Error>(());
                }
                previous = Some(objects[0].id);
                drop(context);
                client.control.send(Echo::Reconnect).await?;
            }
        }
    })
    .await;
    client.stop().await?;
    writer.finish(worker).await?;
    result??;
    visit_replay(path, |packet| {
        if expected.front() == Some(&packet.content.json) {
            expected.pop_front();
        }
        Ok(())
    })
    .await?;
    ensure!(expected.is_empty(), "Missing full frame in replay");
    Ok(())
}
