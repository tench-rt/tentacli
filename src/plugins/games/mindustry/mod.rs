//! Mindustry v8 observer. One Arc connection pairs reliable TCP with UDP snapshots.

mod activity;
mod building;
mod chat;
mod combat;
mod command;
pub mod config;
mod connection;
mod construction;
mod decode;
mod effect;
mod entity;
mod fields;
#[cfg(test)]
pub(crate) mod fixtures;
mod inventory;
mod network;
mod notice;
mod objects;
pub mod opcodes;
mod payload;
mod player;
mod rules;
mod state;
mod stream;
#[cfg(test)]
mod tests;
mod type_io;
mod unit;
mod world;

use async_trait::async_trait;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::client::transport::TransportRead;
use config::Config;
use network::{Live, PacketReader, PacketSerializer};
use opcodes::Opcode;

pub const PLUGIN_LABEL: &str = "mindustry";
const CONFIG: &str = "mindustry/connection.toml";

#[derive(Default)]
pub struct MindustryPlugin {
    config: OnceLock<Config>,
}

impl MindustryPlugin {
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
impl NetworkPlugin for MindustryPlugin {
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

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(30)),
            read_timeout: Some(Duration::from_secs(20)),
            ..Default::default()
        }
    }

    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: CONFIG,
            start_at: "STREAM_BEGIN",
            // The connection packet carries a private USID. Framework traffic
            // also has no bearing on the reconstructed world.
            allowed: |packet| {
                !matches!(
                    packet.metadata.opcode,
                    PacketOpcode::U16(_)
                        | PacketOpcode::U8(Opcode::CONNECT_PACKET | Opcode::TRACE_INFO)
                ) && !matches!(
                    packet.metadata.packet_name.as_str(),
                    "CONNECT_PACKET" | "TRACE_INFO"
                )
            },
            ..Default::default()
        })
    }

    async fn on_connect(
        &self,
        packets: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: SharedContext,
    ) -> anyhow::Result<()> {
        let config = &self.config()?.connection;
        let identity = connection::Identity::load(&config.identity_file)?;
        let live = Live::open(config, &identity, packets).await?;
        context.write().await.insert(live);
        Ok(())
    }

    async fn read_next_packet(
        &self,
        rx: &mut dyn TransportRead,
        reader: &mut dyn BytesRead,
        buffer: &mut Vec<u8>,
        context: &SharedContext,
    ) -> Result<Packet, AttemptError> {
        network::receive(rx, reader, buffer, context).await
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<Live>();
        ctx.remove::<stream::Transfers>();
        ctx.remove::<world::World>();
    }
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn object_lookup(&self) -> Option<ObjectLookup> {
        Some(objects::lookup)
    }

    fn object_source(&self) -> Option<ObjectSource> {
        Some(objects::source())
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            // The final chunk becomes a WORLD_STREAM before world handlers run.
            Box::new(stream::StreamProcessor),
            Box::new(connection::ConnectionProcessor),
            Box::new(world::MapProcessor),
            Box::new(entity::EntityProcessor),
            Box::new(building::BuildingProcessor),
            Box::new(state::StateProcessor),
            Box::new(chat::ChatProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(combat::CombatProcessor),
            Box::new(construction::ConstructionProcessor),
            Box::new(inventory::InventoryProcessor),
            Box::new(payload::PayloadProcessor),
            Box::new(command::CommandProcessor),
            Box::new(effect::EffectProcessor),
            Box::new(rules::RulesProcessor),
            Box::new(notice::NoticeProcessor),
        ]
    }
}
