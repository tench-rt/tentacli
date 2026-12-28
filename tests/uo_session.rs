#![cfg(feature = "uo")]

#[path = "fixtures/uo.rs"]
mod fixtures;

use std::sync::Arc;
use std::time::Duration;

use tentacli::client::prelude::*;
use tentacli::plugins::games::uo::{config::Config, game, login, opcodes::Opcode, protocol};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{RwLock, mpsc};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

const WAIT: Duration = Duration::from_secs(8);
const SECRET: &str = "sample-password";
const RELAY_KEY: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

// Independent wire fixtures verified with ServUO 57.4 Compression.Compress.
// The first and last blocks deliberately carry more than one UO packet.
const FEATURES_AND_VERSION: &[u8] = &[0xB3, 0x03, 0x29, 0x8C, 0xF1, 0x06, 0x9A];
// Five slots, with Mage in slot 1 and Scout in slot 3.
const CHARACTER_LIST: &[u8] = &[
    0x81, 0x7F, 0x95, 0xA0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x01, 0x19, 0xD1, 0xC3, 0xE4, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x03, 0x9B, 0x1B, 0xE2, 0x6E, 0x60, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x58, 0xB4,
];
const CONFIRM_AND_COMPLETE: &[u8] = &[
    0x48, 0x00, 0x82, 0x00, 0xFA, 0xEA, 0x30, 0xBE, 0xEE, 0xDC, 0x4C, 0x73, 0x43, 0x16, 0x2C, 0x58,
    0x80, 0x16, 0x47, 0x10, 0x00, 0x11, 0x1A,
];

struct Session {
    login: TcpListener,
    game: TcpListener,
    login_tx: mpsc::Sender<Echo>,
    game_tx: mpsc::Sender<Echo>,
    game_packets: mpsc::Sender<Vec<Packet>>,
    events: async_broadcast::Receiver<OrderedOutput>,
    cancel: CancellationToken,
    tasks: Vec<Task>,
    packets: Vec<Packet>,
}

impl Session {
    async fn start(configure: impl FnOnce(&mut Config)) -> Self {
        Self::start_with_context(CtxMap::default(), configure).await
    }

    async fn start_with_context(context: CtxMap, configure: impl FnOnce(&mut Config)) -> Self {
        let login = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let game = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut config: Config =
            toml::from_str(include_str!("../src/plugins/games/uo/connection.toml")).unwrap();
        config.connection.host = login.local_addr().unwrap().to_string();
        config.connection.account_name = "tester".into();
        config.connection.password = SECRET.into();
        config.autoselect.shard_name = "^Second$".into();
        config.autoselect.character_name = "^Scout$".into();
        config.common.ping_interval_secs = 1;
        configure(&mut config);

        let ctx = Arc::new(RwLock::new(context));
        let cancel = CancellationToken::new();
        let (output, events) = async_broadcast::broadcast(128);
        let mut tasks = vec![];
        let mut start = |plugin: Arc<dyn NetworkPlugin>| {
            let (tx, rx) = mpsc::channel(16);
            let (packet_tx, packet_rx) = mpsc::channel(16);
            tasks.push(plugin.connect(
                rx,
                tx.clone(),
                packet_tx.clone(),
                packet_rx,
                output.clone(),
                cancel.clone(),
                ctx.clone(),
            ));
            (tx, packet_tx)
        };
        let (game_tx, game_packets) = start(Arc::new(game::GamePlugin::new(&config)));
        let (login_tx, _) = start(Arc::new(login::LoginPlugin::new(config).unwrap()));
        Self {
            login,
            game,
            login_tx,
            game_tx,
            game_packets,
            events,
            cancel,
            tasks,
            packets: vec![],
        }
    }

    async fn until(&mut self, label: ServerLabel, matches: impl Fn(&HandlerOutput) -> bool) {
        loop {
            let event = self.events.recv().await.unwrap();
            for output in event.outputs.iter() {
                if let HandlerOutput::Packets(batch) = output {
                    for packet in batch {
                        let bytes = &packet.content.body;
                        assert!(!packet.content.json.contains(SECRET));
                        assert!(!bytes.windows(SECRET.len()).any(|s| s == SECRET.as_bytes()));
                        assert!(!bytes.windows(4).any(|s| s == RELAY_KEY));
                        assert!(
                            packet
                                .metadata
                                .offsets_info
                                .values()
                                .all(|v| v.offset + v.size <= bytes.len())
                        );
                        self.packets.push(packet.clone());
                    }
                }
                if event.label == label && matches(output) {
                    return;
                }
            }
        }
    }

    async fn choose(&mut self, label: ServerLabel, expected: &[&str]) {
        self.until(label, |output| {
            if let HandlerOutput::Requests(requests) = output
                && let [Request::InitChoice(items, _)] = &requests[..]
            {
                assert_eq!(&**items.0, expected);
                return true;
            }
            false
        })
        .await;
        let tx = if label == login::PLUGIN_LABEL {
            &self.login_tx
        } else {
            &self.game_tx
        };
        tx.send(Echo::Choose(vec![1])).await.unwrap();
    }

    async fn accept_login(&self, modern: bool) -> TcpStream {
        let (mut socket, _) = self.login.accept().await.unwrap();
        if modern {
            let mut seed = [0; 21];
            socket.read_exact(&mut seed).await.unwrap();
            assert_eq!(
                seed,
                [
                    0xEF, 127, 0, 0, 1, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 115, 0, 0, 0, 0
                ]
            );
        } else {
            assert_eq!(socket.read_u32().await.unwrap(), 0x7F00_0001);
        }
        let mut bytes = [0; 62];
        socket.read_exact(&mut bytes).await.unwrap();
        assert_eq!(bytes[0], 0x80);
        check_credentials(&bytes[1..61]);
        assert_eq!(bytes[61], 0xFF);
        socket
    }

    async fn enter_game(&mut self, manual: bool) -> TcpStream {
        let mut socket = self.accept_login(!manual).await;
        let mut servers = vec![0xA8, 0, 86, 0x5D, 0, 2];
        for (index, name) in [(1u16, "First"), (0x123, "Second")] {
            servers.extend(index.to_be_bytes());
            servers.extend(name.as_bytes());
            servers.resize(servers.len() + 38 - name.len(), 0);
        }
        socket.write_all(&servers[..2]).await.unwrap();
        socket.write_all(&servers[2..]).await.unwrap();
        if manual {
            self.choose(login::PLUGIN_LABEL, &["First", "Second"]).await;
        }
        let mut selection = [0; 3];
        socket.read_exact(&mut selection).await.unwrap();
        assert_eq!(selection, [0xA0, 1, 0x23]);

        let mut relay = vec![0x8C];
        relay.extend(if manual { [0, 0, 0, 0] } else { [127, 0, 0, 1] });
        relay.extend(self.game.local_addr().unwrap().port().to_be_bytes());
        relay.extend(RELAY_KEY);
        socket.write_all(&relay).await.unwrap();

        let (mut game, _) = self.game.accept().await.unwrap();
        let mut bytes = [0; 69];
        game.read_exact(&mut bytes).await.unwrap();
        assert_eq!(bytes[..4], RELAY_KEY);
        assert_eq!(bytes[4], 0x91);
        assert_eq!(bytes[5..9], RELAY_KEY);
        check_credentials(&bytes[9..]);
        game
    }

    async fn stop(self) {
        self.cancel.cancel();
        for task in self.tasks {
            task.await.unwrap().unwrap();
        }
    }
}

fn check_credentials(fields: &[u8]) {
    let mut expected = [0; 60];
    expected[..6].copy_from_slice(b"tester");
    expected[30..30 + SECRET.len()].copy_from_slice(SECRET.as_bytes());
    assert_eq!(fields, expected);
}

#[tokio::test]
async fn uo_servuo_login_world_ping_reconnect_and_rejection() {
    timeout(WAIT, async {
        let mut session = Session::start(|_| {}).await;
        let mut world = session.enter_game(false).await;
        world.write_all(FEATURES_AND_VERSION).await.unwrap();
        let mut version = [0; 13];
        world.read_exact(&mut version).await.unwrap();
        assert_eq!(&version, b"\xBD\0\x0D7.0.115.0\0");

        for chunk in CHARACTER_LIST.chunks(7) {
            world.write_all(chunk).await.unwrap();
        }
        let mut play = [0; 73];
        world.read_exact(&mut play).await.unwrap();
        assert_eq!(&play[..5], &[0x5D, 0xED, 0xED, 0xED, 0xED]);
        assert_eq!(&play[5..11], b"Scout\0");
        assert_eq!(&play[37..41], &[0, 0, 0, 0x3F]);
        assert_eq!(&play[65..], &[0, 0, 0, 3, 127, 0, 0, 1]);

        world.write_all(CONFIRM_AND_COMPLETE).await.unwrap();
        session.until(game::PLUGIN_LABEL, |out| {
            matches!(out, HandlerOutput::Requests(r) if matches!(&r[..], [Request::Ready]))
        }).await;
        let confirm = session
            .packets
            .iter()
            .find(|p| p.metadata.packet_name == "LOGIN_CONFIRM")
            .unwrap();
        let json: serde_json::Value = serde_json::from_str(&confirm.content.json).unwrap();
        let activity = game::Processors.activity_source().unwrap();
        let entry = &activity(confirm).events[0];
        assert_eq!(entry.kind, "ENTER_WORLD");
        assert!(entry.text.contains("Scout"));
        assert_eq!(confirm.field_bits(&entry.path), Some(0..32));
        assert_eq!(json["serial"], 42);
        assert_eq!(json["name"], "Scout");
        assert!(!confirm.metadata.offsets_info.contains_key("name"));
        assert_eq!(json["z"], -3);
        assert!(json.get("padding").is_none() && json.get("skip").is_none());
        assert_eq!(confirm.metadata.offsets_info["map_x"].offset, 22);
        assert_eq!(confirm.metadata.offsets_info["z"].offset, 14);
        let selection = session
            .packets
            .iter()
            .find(|p| p.metadata.packet_name == "PLAY_CHARACTER")
            .unwrap();
        let fields: serde_json::Value = serde_json::from_str(&selection.content.json).unwrap();
        assert_eq!(fields["client_ip"], "127.0.0.1");
        assert_eq!(
            fields["client_flags"],
            "0x0000003F: FELUCCA | TRAMMEL | ILSHENAR | MALAS | TOKUNO | TER_MUR"
        );
        assert!(fields.get("padding").is_none() && fields.get("skip").is_none());
        assert_eq!(selection.metadata.offsets_info["slot"].offset, 64);
        assert_eq!(selection.metadata.offsets_info["client_ip"].offset, 68);
        assert_eq!(&selection.content.body[40..64], &[0; 24]);
        assert_eq!(world.read_u16().await.unwrap(), 0x7300);
        drop(world);

        session
            .until(game::PLUGIN_LABEL, |out| {
                matches!(
                    out,
                    HandlerOutput::Disconnected {
                        retry: Some((login::PLUGIN_LABEL, _)),
                        ..
                    }
                )
            })
            .await;
        let mut login = session.accept_login(true).await;
        login.write_all(&[0x82, 3]).await.unwrap();
        session
            .until(login::PLUGIN_LABEL, |out| {
                matches!(
                    out,
                    HandlerOutput::Disconnected {
                        reason: DisconnectReason::Protocol(3),
                        retry: None
                    }
                )
            })
            .await;
        session.stop().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_servuo_compressed_game_packets_match_the_inspector() {
    timeout(WAIT, async {
        let mut session = Session::start(|config| config.common.ping_interval_secs = 60).await;
        let mut world = session.enter_game(false).await;
        world.write_all(CHARACTER_LIST).await.unwrap();
        let mut play = [0; 73];
        world.read_exact(&mut play).await.unwrap();
        assert_eq!(play[0], Opcode::PLAY_CHARACTER);

        // Login, rejection and logout have separate state transitions.
        let samples: Vec<_> = fixtures::server_frames()
            .filter(|f| !matches!(f.raw[0], 0x82 | 0x8C | 0xA8 | 0xD1))
            .collect();
        let stream: Vec<_> = samples
            .iter()
            .flat_map(|f| f.compressed.iter().copied())
            .collect();
        for chunk in stream.chunks(37) {
            world.write_all(chunk).await.unwrap();
        }
        let last = samples.last().unwrap();
        session.until(game::PLUGIN_LABEL, |out| {
            matches!(out, HandlerOutput::Packets(batch) if batch.iter().any(|packet|
                matches!(packet.metadata.opcode, PacketOpcode::U8(opcode) if opcode == last.raw[0])
                && packet.metadata.packet_size == last.raw.len()
                && last.raw.ends_with(&packet.content.body)
            ))
        }).await;
        let packets: Vec<_> = session
            .packets
            .iter()
            .filter(|p| p.metadata.packet_type == PacketType::Incoming)
            .skip_while(|p| !matches!(p.metadata.opcode, PacketOpcode::U8(Opcode::WEATHER)))
            .collect();
        assert_eq!(packets.len(), samples.len());
        let activity = game::Processors.activity_source().unwrap();
        for (packet, sample) in packets.into_iter().zip(samples) {
            assert_eq!(
                u8::try_from(&packet.metadata.opcode).unwrap(),
                sample.raw[0],
                "{}",
                sample.class
            );
            assert_eq!(
                packet.metadata.packet_size,
                sample.raw.len(),
                "{}",
                sample.class
            );
            let json: serde_json::Value = serde_json::from_str(&packet.content.json).unwrap();
            if matches!(
                sample.class,
                "DamagePacket" | "DamagePacketOld" | "DisplayBuyListHS"
            ) {
                let event = &activity(packet).events[0];
                assert_eq!(event.objects, [42]);
                assert!(packet.field_bits(&event.path).is_some());
            }
            assert_eq!(
                json.pointer(sample.path),
                Some(&sample.expected),
                "{}",
                sample.class
            );
        }
        let mut version = [0; 13];
        world.read_exact(&mut version).await.unwrap();
        assert_eq!(&version, b"\xBD\0\x0D7.0.115.0\0");

        let config: Config =
            toml::from_str(include_str!("../src/plugins/games/uo/connection.toml")).unwrap();
        let movement = protocol::request(
            Opcode::MOVE_REQUEST,
            serde_json::json!({
                "direction": 2, "sequence": 3, "fast_walk_key": 42
            }),
            &config,
        )
        .unwrap();
        let menu = protocol::request(
            Opcode::EXTENDED_COMMAND,
            serde_json::json!({
                "command": 0x13, "serial": 42
            }),
            &config,
        )
        .unwrap();
        session
            .game_packets
            .send(vec![movement, menu])
            .await
            .unwrap();
        let mut reply = [0; 16];
        world.read_exact(&mut reply).await.unwrap();
        assert_eq!(
            reply.as_slice(),
            fixtures::hex("02 02 03 0000002A BF 0009 0013 0000002A")
        );
        session.stop().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_resolves_mobile_names_automatically_without_pings() {
    timeout(WAIT, async {
        let mut session = Session::start(|config| {
            config.common.compression = false;
            config.common.ping_interval_secs = 0;
        })
        .await;
        let mut world = session.enter_game(false).await;
        let movement = fixtures::hex("77 000008DD 0191 0630 0637 14 05 83F9 02 07");
        world.write_all(&[0x55]).await.unwrap();
        world.write_all(&movement).await.unwrap();
        world.write_all(&movement).await.unwrap();
        let mut query = [0; 7];
        world.read_exact(&mut query).await.unwrap();
        assert_eq!(query.as_slice(), fixtures::hex("98 0007 000008DD"));

        let mut reply = query.to_vec();
        reply[2] = 37;
        reply.extend(b"Rowan");
        reply.resize(37, 0);
        reply.extend(&movement);
        let remove = fixtures::hex("1D 000008DD");
        reply.extend(&remove);
        world.write_all(&reply).await.unwrap();
        let removed = |out: &HandlerOutput| {
            matches!(out, HandlerOutput::Packets(batch) if batch.iter().any(|packet|
                packet.metadata.packet_name == "REMOVE_OBJECT"))
        };
        session.until(game::PLUGIN_LABEL, removed).await;
        world.write_all(&remove).await.unwrap();
        session.until(game::PLUGIN_LABEL, removed).await;
        let packets: Vec<_> = session
            .packets
            .iter()
            .filter(|packet| {
                matches!(
                    packet.metadata.packet_name.as_str(),
                    "MOBILE_MOVING" | "REMOVE_OBJECT"
                )
            })
            .map(|packet| serde_json::from_str::<serde_json::Value>(&packet.content.json).unwrap())
            .collect();
        assert_eq!(packets.len(), 5);
        assert!(packets[0].get("name").is_none());
        assert_eq!(packets[2]["name"], "Rowan");
        assert_eq!(packets[2]["body_name"], "Human Female");
        assert_eq!(packets[3]["name"], "Rowan");
        assert_eq!(packets[3]["serial"], 2269);
        assert_eq!(packets[3]["serial_hex"], "0x000008DD");
        assert_eq!(packets[3]["object_type"], "Human");
        assert_eq!(packets[3]["body_name"], "Human Female");
        // A duplicate removal preserves the cached identity without reporting
        // that the mobile left view twice.
        let mut first_remove = packets[3].clone();
        assert_eq!(
            first_remove.as_object_mut().unwrap().remove("left_view"),
            Some(true.into())
        );
        assert_eq!(packets[4], first_remove);
        let source = game::Processors.activity_source().unwrap();
        let transitions: Vec<_> = session
            .packets
            .iter()
            .filter(|packet| {
                matches!(
                    packet.metadata.packet_name.as_str(),
                    "MOBILE_MOVING" | "REMOVE_OBJECT"
                )
            })
            .flat_map(|packet| source(packet).events)
            .map(|event| event.kind)
            .collect();
        assert_eq!(transitions, ["APPEARED", "LEFT_VIEW"]);
        assert!(
            timeout(Duration::from_millis(350), world.read_u8())
                .await
                .is_err()
        );
        session.stop().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_custom_and_malformed_packets_preserve_the_next_frame() {
    timeout(WAIT, async {
        let mut session = Session::start(|config| {
            config.common.compression = false;
            config.packet_lengths.insert(0xFF, 3);
        })
        .await;
        let mut world = session.enter_game(false).await;
        let mut stream = fixtures::hex("FF 0102 8F 0005 AABB BF 0008 CAFE 010203");
        // A truncated negotiation block must never expose key data on error.
        stream.extend(fixtures::hex("E3 000B 00000020"));
        stream.extend(RELAY_KEY);
        stream.extend(fixtures::hex("BF 0006 0008 02 73 42"));
        world.write_all(&stream).await.unwrap();
        session
            .until(game::PLUGIN_LABEL, |out| {
                matches!(out, HandlerOutput::Packets(batch) if batch.iter().any(|packet|
                    packet.metadata.packet_type == PacketType::Incoming
                    && packet.metadata.packet_name == "PING" && packet.content.body == [0x42]
                ))
            })
            .await;

        let frames: Vec<_> = session
            .packets
            .iter()
            .skip_while(|p| p.metadata.packet_name != "UNKNOWN_0xFF")
            .filter(|p| p.metadata.packet_type == PacketType::Incoming)
            .collect();
        assert_eq!(frames.len(), 6);
        assert_eq!(frames[0].content.body, [1, 2]);
        assert_eq!(frames[1].content.body, [0xAA, 0xBB]);
        assert_eq!(frames[2].metadata.offsets_info["arguments"].offset, 2);
        assert_eq!(frames[3].content.body, [0; 8]);
        let map: serde_json::Value = serde_json::from_str(&frames[4].content.json).unwrap();
        assert_eq!(map["command_name"], "MAP_CHANGE");
        assert_eq!(map["map"], 2);
        assert_eq!(frames[4].metadata.offsets_info["command_name"].size, 2);
        assert_eq!(frames[4].metadata.offsets_info["map"].offset, 2);
        session.stop().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_legacy_uncompressed_with_interactive_choices() {
    timeout(WAIT, async {
        let mut session = Session::start(|config| {
            config.game.version = [6, 0, 1, 7];
            config.common.compression = false;
            config.autoselect.shard_name.clear();
            config.autoselect.character_name.clear();
        })
        .await;
        let mut world = session.enter_game(true).await;
        let mut list = vec![0xB9, 0, 1, 0xA9, 0, 185, 3];
        for name in ["Mage", "", "Scout"] {
            list.extend(name.as_bytes());
            list.resize(list.len() + 30 - name.len(), 0);
            list.extend(SECRET.as_bytes());
            list.resize(list.len() + 30 - SECRET.len(), 0);
        }
        list.push(0);
        world.write_all(&list).await.unwrap();
        session.choose(game::PLUGIN_LABEL, &["Mage", "Scout"]).await;
        let mut play = [0; 73];
        world.read_exact(&mut play).await.unwrap();
        assert_eq!(&play[5..11], b"Scout\0");
        assert_eq!(&play[65..69], &[0, 0, 0, 2]);
        let confirm = fixtures::server_frames()
            .find(|frame| frame.class == "LoginConfirm")
            .unwrap();
        world.write_all(&confirm.raw).await.unwrap();
        // An idle popup is advisory. A character-in-world error ends the session.
        world
            .write_all(&[0x55, 0x53, 7, 0x73, 42, 0x53, 5])
            .await
            .unwrap();
        session
            .until(game::PLUGIN_LABEL, |out| {
                matches!(
                    out,
                    HandlerOutput::Disconnected {
                        reason: DisconnectReason::Protocol(5),
                        retry: None
                    }
                )
            })
            .await;
        let confirm = session
            .packets
            .iter()
            .find(|packet| packet.metadata.packet_name == "LOGIN_CONFIRM")
            .unwrap();
        let fields: serde_json::Value = serde_json::from_str(&confirm.content.json).unwrap();
        assert_eq!(fields["name"], "Scout");
        assert_eq!(fields["is_self"], true);
        assert!(
            session
                .packets
                .iter()
                .any(|p| { p.metadata.packet_name == "PING" && p.content.body == [42] })
        );
        session.stop().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_creation_stops_if_the_starting_city_is_missing_or_truncated() {
    timeout(WAIT, async {
        for city_count in [0, 1] {
            let mut session = Session::start(|config| {
                config.common.compression = false;
                config.common.create_character_if_empty = true;
                config.common.new_character_name = Some("Scout".into());
            })
            .await;
            let mut world = session.enter_game(false).await;
            let mut list = vec![0xA9, 0, 65, 1];
            list.resize(64, 0);
            list.push(city_count);
            world.write_all(&list).await.unwrap();
            session
                .until(game::PLUGIN_LABEL, |out| {
                    matches!(
                        out,
                        HandlerOutput::Disconnected {
                            reason: DisconnectReason::Requested,
                            retry: None
                        }
                    )
                })
                .await;
            assert_eq!(world.read(&mut [0]).await.unwrap(), 0);
            session.stop().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uo_creation_is_opt_in_and_requires_an_empty_character_list() {
    timeout(WAIT, async {
        for (create, occupied) in [(false, false), (true, true), (true, false)] {
            let mut session = Session::start(|config| {
                config.common.compression = false;
                config.common.create_character_if_empty = create;
                config.common.new_character_name = Some("Scout".into());
            })
            .await;
            let mut world = session.enter_game(false).await;
            // A slot, a modern city, feature flags, and a last-slot hint.
            let mut list = vec![0xA9, 0, 160, 1];
            if occupied {
                list.extend(b"Other");
            }
            list.resize(64, 0);
            list.extend([1, 3]);
            list.extend(b"New Haven");
            list.resize(160, 0);
            world.write_all(&list).await.unwrap();
            if create && !occupied {
                let mut packet = [0; 106];
                world.read_exact(&mut packet).await.unwrap();
                assert_eq!(packet[..10], fixtures::hex("F8 EDEDEDED FFFFFFFF 00"));
                assert_eq!(&packet[10..16], b"Scout\0");
                assert_eq!(packet[54], 1);
                assert_eq!(&packet[70..74], &[2, 45, 35, 10]);
                assert_eq!(&packet[92..94], &[0, 3]);
                assert_eq!(&packet[98..102], &[127, 0, 0, 1]);
                // A duplicate list must be visible but cannot trigger another creation.
                world.write_all(&list).await.unwrap();
                world.write_all(&[0x55]).await.unwrap();
                session.until(game::PLUGIN_LABEL, |out| {
                    matches!(out, HandlerOutput::Requests(r) if matches!(&r[..], [Request::Ready]))
                }).await;
                let count = |name| {
                    session
                        .packets
                        .iter()
                        .filter(|p| p.metadata.packet_name == name)
                        .count()
                };
                assert_eq!(count("CREATE_CHARACTER"), 1);
                assert_eq!(count("CHARACTER_LIST"), 2);
                let create = session
                    .packets
                    .iter()
                    .find(|p| p.metadata.packet_name == "CREATE_CHARACTER")
                    .unwrap();
                let fields: serde_json::Value = serde_json::from_str(&create.content.json).unwrap();
                assert_eq!(fields["client_ip"], "127.0.0.1");
                assert!(fields.get("padding").is_none() && fields.get("padding2").is_none());
                assert_eq!(create.metadata.offsets_info["client_flags"].offset, 41);
                assert_eq!(create.metadata.offsets_info["race_gender"].offset, 69);
                let list = session
                    .packets
                    .iter()
                    .find(|p| p.metadata.packet_name == "CHARACTER_LIST")
                    .unwrap();
                let json: serde_json::Value = serde_json::from_str(&list.content.json).unwrap();
                assert_eq!(json["cities"][0]["name"], "New Haven");
                assert_eq!(list.metadata.offsets_info["cities/0/name"].offset, 63);
            } else {
                // In particular, a failed regex match must never create a second character.
                session
                    .until(game::PLUGIN_LABEL, |out| {
                        matches!(
                            out,
                            HandlerOutput::Disconnected {
                                reason: DisconnectReason::Requested,
                                retry: None
                            }
                        )
                    })
                    .await;
                assert_eq!(world.read(&mut [0]).await.unwrap(), 0);
            }
            session.stop().await;
        }
    })
    .await
    .unwrap();
}

#[cfg(all(feature = "recording", feature = "replay"))]
#[tokio::test]
async fn uo_replay_restores_the_selected_character_without_authentication() {
    use tentacli::plugins::utils::recording::{Recorder, Settings};
    use tentacli::plugins::utils::replay::{Input, Replay};
    use tentacli::plugins::utils::session::{BEGIN, INCOMING, decode_incoming, ten};

    timeout(WAIT, async {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uo.ten");
        let (recorder, worker) = Recorder::start(Settings::default(), None).unwrap();
        let mut ctx = CtxMap::default();
        ctx.insert(recorder.clone());
        let mut live =
            Session::start_with_context(ctx, |config| config.common.ping_interval_secs = 60).await;
        let mut world = live.enter_game(false).await;
        world.write_all(CHARACTER_LIST).await.unwrap();
        let mut play = [0; 73];
        world.read_exact(&mut play).await.unwrap();
        assert_eq!(play[0], Opcode::PLAY_CHARACTER);
        world.write_all(CONFIRM_AND_COMPLETE).await.unwrap();
        live.until(game::PLUGIN_LABEL, |out| {
            matches!(out, HandlerOutput::Packets(batch) if batch.iter().any(|packet|
                packet.metadata.packet_name=="LOGIN_COMPLETE"))
        })
        .await;
        let expected = live
            .packets
            .iter()
            .filter(|p| {
                matches!(
                    p.metadata.packet_name.as_str(),
                    "LOGIN_CONFIRM" | "LOGIN_COMPLETE"
                )
            })
            .map(|p| serde_json::to_value(p).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), 2);
        assert!(
            expected[0]["content"]["json"]
                .as_str()
                .unwrap()
                .contains("Scout")
        );
        recorder.save(path.clone()).await.unwrap();
        live.stop().await;
        recorder.finish(worker).await.unwrap();

        let mut file = ten::Reader::open(std::fs::File::open(&path).unwrap()).unwrap();
        let mut names = Vec::new();
        for index in 0..file.index().len() {
            for row in file.read_block(index).unwrap().records() {
                for secret in [SECRET.as_bytes(), b"tester", &RELAY_KEY, b"Mage"] {
                    assert!(!row.data.windows(secret.len()).any(|part| part == secret));
                }
                match row.tag {
                    BEGIN => assert!(row.data.starts_with(b"uo-game\0")),
                    INCOMING => names.push(decode_incoming(row.data).unwrap().metadata.packet_name),
                    _ => panic!("Unexpected login traffic"),
                }
            }
        }
        assert_eq!(names, ["LOGIN_CONFIRM", "LOGIN_COMPLETE"]);

        let (tx, mut rx) = async_broadcast::broadcast(16);
        let mut offline = CtxMap::new();
        offline.insert(Input {
            path: Some(path),
            realtime: Some(false),
        });
        let context = Arc::new(RwLock::new(offline));
        let tasks = Replay
            .get_tasks(
                rx.clone(),
                Arc::default(),
                CancellationToken::new(),
                context.clone(),
            )
            .unwrap();
        drop(tx);
        let mut actual = Vec::new();
        while let Ok(out) = rx.recv().await {
            for output in out.outputs.iter() {
                if let HandlerOutput::Packets(batch) = output {
                    actual.extend(batch.iter().map(|p| serde_json::to_value(p).unwrap()));
                }
            }
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }
        assert_eq!(actual, expected);
        let source = game::Processors.object_source().unwrap();
        let player = (source.inspect)(&*context.read().await, 42).unwrap();
        assert_eq!(player["name"], "Scout");
    })
    .await
    .unwrap();
}
