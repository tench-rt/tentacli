//! Original Windward (Steam build 1897873). A direct TNet connection
//! advertises the same observer flag as /obs, without spawning a ship.

mod activity;
mod avatar;
mod calls;
mod chat;
mod combat;
pub mod config;
mod connection;
mod creation;
mod data;
mod fields;
#[cfg(test)]
pub(crate) mod fixtures;
mod map;
mod movement;
mod network;
mod objects;
pub mod opcodes;
mod player;
mod territory;
#[cfg(test)]
mod tests;
mod zone;

use async_trait::async_trait;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::SharedContext;
use crate::client::prelude::*;
use config::Config;
use connection::Live;
use network::{PacketReader, PacketSerializer};
use opcodes::Opcode;

pub const PLUGIN_LABEL: &str = "windward";
const CONFIG: &str = "windward/connection.toml";

#[derive(Default)]
pub struct WindwardPlugin {
    config: OnceLock<Config>,
}

impl WindwardPlugin {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        config.validate()?;
        Ok(Self {
            config: OnceLock::from(config),
        })
    }

    fn config(&self) -> anyhow::Result<&Config> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config: Config = ConfigParser::parse_from_file(CONFIG)?;
        config.validate()?;
        Ok(self.config.get_or_init(|| config))
    }
}

#[async_trait]
impl NetworkPlugin for WindwardPlugin {
    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn protocol(&self) -> Protocol {
        Protocol::TCP
    }

    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        Ok(Some(self.config()?.connection.host.clone()))
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader)
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(PacketSerializer)
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(connection::Identify)]
    }

    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: CONFIG,
            start_at: "RESPONSE_ID",
            // A custom capture boundary must still exclude file transfers,
            // aliases, account metadata and admin credentials.
            allowed: |packet| match packet.metadata.opcode {
                PacketOpcode::U8(
                    Opcode::REQUEST_SET_ALIAS
                    | Opcode::REQUEST_VERIFY_ADMIN
                    | Opcode::REQUEST_CREATE_ADMIN
                    | Opcode::REQUEST_REMOVE_ADMIN
                    | Opcode::RESPONSE_VERIFY_ADMIN
                    | Opcode::REQUEST_LOAD_FILE
                    | Opcode::REQUEST_SAVE_FILE
                    | Opcode::RESPONSE_LOAD_FILE
                    | Opcode::RESPONSE_GET_FILE_LIST,
                ) => false,
                PacketOpcode::U8(id) => calls::recordable(id, &packet.content.body),
                _ => true,
            },
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(60)),
            read_timeout: Some(Duration::from_secs(45)),
            ..Default::default()
        }
    }

    async fn on_connect(
        &self,
        packets: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        cancel: &CancellationToken,
        context: SharedContext,
    ) -> anyhow::Result<()> {
        context.write().await.insert(Live::new(
            self.config()?.connection.clone(),
            packets,
            cancel.clone(),
        ));
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        // Fast replay keeps the last frame inspectable. init clears it
        // before any later stream, even if it reuses the same channel.
        #[cfg(all(feature = "replay", feature = "tui"))]
        if ctx.get::<Live>().is_none()
            && ctx
                .get::<crate::plugins::utils::replay::ReplayTime>()
                .is_some()
        {
            return;
        }
        ctx.remove::<Live>();
        if let Some(world) = ctx.get_mut::<objects::World>() {
            world.reset();
        }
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
            Box::new(connection::ConnectionProcessor),
            Box::new(zone::ZoneProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(calls::CallProcessor),
        ]
    }
}
