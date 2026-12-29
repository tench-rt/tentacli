//! Vanilla Terraria PC 1.4.6.2 direct-IP observer. A connection occupies
//! one player slot and receives the world sections around spawn.

mod activity;
mod buff;
mod catalog;
mod chat;
mod combat;
pub mod config;
mod connection;
mod effects;
mod events;
mod fields;
#[cfg(test)]
pub(crate) mod fixtures;
mod furniture;
mod inventory;
mod item;
mod journey;
mod movement;
mod network;
mod npc;
mod objects;
pub mod opcodes;
mod player;
mod projectile;
mod terrain;
#[cfg(test)]
mod tests;
mod wiring;

use async_trait::async_trait;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::SharedContext;
use crate::client::prelude::*;
use config::Config;
use connection::{Live, Phase};
use network::{PacketReader, PacketSerializer};
use opcodes::Opcode;

pub const PLUGIN_LABEL: &str = "terraria";
const CONFIG: &str = "terraria/connection.toml";

#[derive(Default)]
pub struct TerrariaPlugin {
    config: OnceLock<Config>,
}

impl TerrariaPlugin {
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
impl NetworkPlugin for TerrariaPlugin {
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
        vec![Box::new(connection::Hello::default())]
    }

    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: CONFIG,
            start_at: "PLAYER_INFO",
            // Server advertisements and platform identities may contain local
            // host names, external IPs and platform account IDs.
            allowed: |packet| {
                !matches!(
                    packet.metadata.opcode,
                    PacketOpcode::U8(
                        Opcode::SEND_PASSWORD
                            | Opcode::CLIENT_UUID
                            | Opcode::HOST_TOKEN
                            | Opcode::SERVER_INFO
                            | Opcode::PLAYER_PLATFORM_INFO
                            | Opcode::SOCIAL_HANDSHAKE
                    )
                )
            },
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(90)),
            read_timeout: Some(Duration::from_secs(90)),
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
        context.write().await.insert(Live {
            config: self.config()?.connection.clone(),
            phase: Phase::Hello,
            packets,
            cancel: cancel.clone(),
        });
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        // A TEN end marker is the last inspectable frame in fast replay.
        // The next stream calls ConnectionProcessor::init before its first
        // packet, so objects never cross a recorded reconnect.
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
            Box::new(terrain::TerrainProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(chat::ChatProcessor),
            Box::new(combat::CombatProcessor),
            Box::new(buff::BuffProcessor),
            Box::new(journey::JourneyProcessor),
            Box::new(events::EventProcessor),
            Box::new(effects::EffectProcessor),
            Box::new(wiring::WiringProcessor),
            Box::new(inventory::InventoryProcessor),
            Box::new(furniture::FurnitureProcessor),
            Box::new(item::ItemProcessor),
            Box::new(movement::MovementProcessor),
            Box::new(npc::NpcProcessor),
            Box::new(projectile::ProjectileProcessor),
        ]
    }
}
