//! OpenArena spectator over UDP.

mod activity;
pub mod config;
mod connection;
mod decode;
mod delta;
mod follow;
mod huffman;
mod items;
mod labels;
mod map;
mod message;
mod network;
mod notice;
pub mod opcodes;
mod player;
mod pure;
mod session;
#[cfg(test)]
mod tests;
mod triggers;
mod world;

use async_trait::async_trait;
use std::sync::{Arc, OnceLock};
use tokio::sync::{RwLock, mpsc::Sender};
use tokio_util::sync::CancellationToken;

use crate::client::prelude::*;
use config::{Config, Reconnect};
use network::{PacketReader, PacketSerializer};
use session::{Phase, Session};

pub const PLUGIN_LABEL: &str = "openarena";

#[derive(Default)]
pub struct OpenArenaPlugin {
    config: OnceLock<Arc<Config>>,
}

impl OpenArenaPlugin {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        config.validate()?;
        Ok(Self {
            config: OnceLock::from(Arc::new(config)),
        })
    }

    fn config(&self) -> anyhow::Result<&Arc<Config>> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config = Config::load()?;
        Ok(self.config.get_or_init(|| Arc::new(config)))
    }
}

#[async_trait]
impl NetworkPlugin for OpenArenaPlugin {
    #[cfg(any(feature = "recording", feature = "replay"))]
    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: "openarena/connection.toml",
            start_at: "SVC_GAMESTATE",
            allowed: |packet| !matches!(packet.metadata.opcode, PacketOpcode::Text(_)),
            describe: |ctx| {
                Ok(Session::get(ctx)?
                    .config
                    .game
                    .protocol
                    .to_le_bytes()
                    .to_vec())
            },
            normalize: Some(|body, ctx| message::normalize(body, Session::get(ctx)?)),
            // A datagram may also carry a snapshot after the initial gamestate.
            starts: |packet, opcode| {
                packet.metadata.packet_name == opcode
                    || (opcode == "SVC_GAMESTATE" && packet.content.json.contains("\"gamestate\":"))
            },
            restore: |data, ctx| {
                let config = Config {
                    connection: config::Connection {
                        host: String::new(),
                        password: String::new(),
                        guid: String::new(),
                    },
                    game: config::Game {
                        name: String::new(),
                        protocol: u16::from_le_bytes(data.try_into()?),
                        legacy: false,
                        pak_dir: Config::load().ok().and_then(|cfg| cfg.game.pak_dir),
                    },
                    spectator: Default::default(),
                    reconnect: Default::default(),
                };
                let mut session = Session::new(Arc::new(config));
                session.phase = Phase::Replay;
                ctx.insert(session);
                Ok(())
            },
        })
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn protocol(&self) -> Protocol {
        Protocol::UDP
    }

    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        Ok(Some(self.config()?.connection.host.clone()))
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        self.config()
            .map(|cfg| cfg.reconnect.policy())
            .unwrap_or_else(|_| Reconnect::default().policy())
    }

    async fn on_connect(
        &self,
        _: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        context
            .write()
            .await
            .insert(Session::new(self.config()?.clone()));
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<Session>();
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(connection::Builder)]
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader::default())
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(PacketSerializer)
    }
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn object_lookup(&self) -> Option<ObjectLookup> {
        Some(world::lookup)
    }

    fn object_source(&self) -> Option<ObjectSource> {
        Some(world::source())
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            // Capture commits after the first processor. Decode the channel
            // here so recording can see SVC_GAMESTATE in a compound message.
            // Text packets already have a name and are excluded from capture.
            Box::new(message::ChannelProcessor),
            Box::new(connection::HandshakeProcessor),
            Box::new(notice::NoticeProcessor),
        ]
    }
}
