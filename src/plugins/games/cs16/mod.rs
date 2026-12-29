//! CS 1.6 observer. HLTV is the default. An opt-in Steam client can
//! join a playing team without launching the graphical game.

mod activity;
mod chat;
mod combat;
pub mod config;
#[cfg(test)]
pub(crate) mod fixtures;
mod goldsrc;
mod hud;
mod inventory;
mod message;
mod models;
mod objectives;
mod objects;
pub mod opcodes;
mod player;
mod rounds;
mod teams;
#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::SharedContext;
use crate::client::prelude::*;
use config::Config;
use goldsrc::{
    channel::Live,
    connection::{SteamRuntime, SteamSession},
    network::{PacketReader, PacketSerializer},
    state::State,
};

pub const PLUGIN_LABEL: &str = "cs16";
const CONFIG: &str = "cs16/connection.toml";

use objects::Game;

#[derive(Default)]
pub struct Cs16Plugin {
    config: OnceLock<Config>,
    steam: OnceLock<Result<Arc<SteamRuntime>, String>>,
}

impl Cs16Plugin {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        Ok(Self {
            config: OnceLock::from(config.prepared()?),
            steam: OnceLock::new(),
        })
    }

    fn config(&self) -> anyhow::Result<&Config> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config: Config = ConfigParser::parse_from_file(CONFIG)?;
        let config = config.prepared()?;
        Ok(self.config.get_or_init(|| config))
    }

    fn steam(&self) -> anyhow::Result<Arc<SteamRuntime>> {
        // SteamAPI_Init writes Breakpad diagnostics directly to the
        // terminal. Initialize once before the TUI and keep the runtime
        // alive across retries. Each connection gets a fresh ticket.
        self.steam
            .get_or_init(|| {
                SteamRuntime::init()
                    .map(Arc::new)
                    .map_err(|e| format!("{e:#}"))
            })
            .clone()
            .map_err(anyhow::Error::msg)
    }
}

#[async_trait]
impl NetworkPlugin for Cs16Plugin {
    fn prepare_runtime(&self) {
        if self
            .config()
            .is_ok_and(|config| config.connection.team.is_player())
        {
            let _ = self.steam();
        }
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

    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: CONFIG,
            start_at: "SVC_SERVERINFO",
            // Exclude the connectionless exchange even when the capture
            // boundary is overridden. Fragments are reassembled by the reader.
            allowed: |packet| !matches!(packet.metadata.opcode, PacketOpcode::Text(_)),
            starts: |packet, opcode| {
                packet.metadata.packet_name == opcode
                    || serde_json::from_str::<serde_json::Value>(&packet.content.json)
                        .ok()
                        .and_then(|value| {
                            value["commands"]
                                .as_array()
                                .map(|rows| rows.iter().any(|row| row.get(opcode).is_some()))
                        })
                        .unwrap_or(false)
            },
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(30)),
            read_timeout: Some(Duration::from_secs(15)),
            ..Default::default()
        }
    }

    fn recovery_action(&self, reason: &DisconnectReason, _: u32) -> RecoveryAction {
        if reason.is_transient() || matches!(reason, DisconnectReason::Protocol(2)) {
            RecoveryAction::Retry
        } else {
            RecoveryAction::Stop
        }
    }

    async fn on_connect(
        &self,
        packets: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        cancel: &CancellationToken,
        context: SharedContext,
    ) -> anyhow::Result<()> {
        let mut live = Live::new(self.config()?.connection.clone());
        if live.config.team.is_player() {
            live.steam = Some(SteamSession::new(self.steam()?));
        }
        context.write().await.insert(live);
        tokio::spawn(goldsrc::channel::keep_alive(
            context,
            packets,
            cancel.clone(),
        ));
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        // Preserve the last frame for offline inspection. The next TEN
        // stream initializes a fresh world before it processes any messages.
        if ctx.remove::<Live>().is_some() {
            if let Some(state) = ctx.get_mut::<State>() {
                *state = State {
                    epoch: state.epoch,
                    ..State::default()
                };
            }
            ctx.remove::<Game>();
        }
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(goldsrc::connection::Builder)]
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

    fn object_source(&self) -> Option<ObjectSource> {
        Some(objects::source())
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            Box::new(message::ChannelProcessor),
            Box::new(goldsrc::connection::ConnectionProcessor),
        ]
    }
}

// Services and registered game messages alternate inside a single datagram.
// Route one command at a time to keep their original order and cursor.
fn command_processors() -> Vec<Box<dyn Processor>> {
    vec![
        Box::new(goldsrc::server::SignonProcessor),
        Box::new(goldsrc::control::ControlProcessor),
        Box::new(goldsrc::users::UserInfoProcessor),
        Box::new(goldsrc::delta::DeltaProcessor),
        Box::new(goldsrc::resources::ResourceProcessor),
        Box::new(goldsrc::entities::EntityProcessor),
        Box::new(goldsrc::effects::EffectsProcessor),
        Box::new(hud::HudProcessor),
        Box::new(inventory::InventoryProcessor),
        Box::new(rounds::RoundProcessor),
        Box::new(teams::TeamProcessor),
        Box::new(combat::CombatProcessor),
        Box::new(player::PlayerProcessor),
        Box::new(chat::ChatProcessor),
        Box::new(objectives::ObjectiveProcessor),
    ]
}
