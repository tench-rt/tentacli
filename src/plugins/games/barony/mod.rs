//! Direct-IP observer for Barony LAN sessions.

use async_trait::async_trait;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

mod activity;
mod chat;
mod chest;
mod combat;
pub mod config;
mod decode;
mod delivery;
mod effects;
mod entity;
mod events;
mod fields;
mod fixture;
#[cfg(test)]
pub(crate) mod fixtures;
mod follower;
mod frame;
mod heartbeat;
mod inventory;
mod level;
mod lobby;
mod movement;
mod network;
pub mod opcodes;
mod particle;
mod player;
mod shop;
mod sound;
#[cfg(test)]
mod tests;

use self::config::Config;
use self::lobby::Session;
use self::network::{PacketReader, PacketSerializer};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::client::transport::TransportRead;

pub const PLUGIN_LABEL: &str = "barony";

#[derive(Clone, Default)]
pub struct BaronyPlugin {
    config: Arc<OnceLock<Config>>,
}

impl BaronyPlugin {
    pub fn new(config: Config) -> Self {
        Self {
            config: Arc::new(OnceLock::from(config)),
        }
    }

    fn config(&self) -> anyhow::Result<&Config> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config = ConfigParser::parse_from_file("barony/connection.toml")?;
        Ok(self.config.get_or_init(|| config))
    }
}

#[async_trait]
impl NetworkPlugin for BaronyPlugin {
    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(self.clone())]
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader)
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(PacketSerializer)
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
            config: "barony/connection.toml",
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        // Local deadlines for the first HELO and subsequent UDP silence.
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(10)),
            read_timeout: Some(Duration::from_secs(30)),
            ..Default::default()
        }
    }

    fn recovery_action(&self, reason: &DisconnectReason, _: u32) -> RecoveryAction {
        // A lost HELO may leave a slot allocated. Never repeat an unanswered JOIN.
        match reason {
            DisconnectReason::InitializationTimeout => RecoveryAction::Stop,
            DisconnectReason::ConnectFailed(_) | DisconnectReason::ConnectTimeout
                if reason.is_transient() =>
            {
                RecoveryAction::Retry
            }

            // After a broken UDP session the host may need time to free our slot.
            reason if reason.is_transient() => RecoveryAction::RetryAfter(Duration::from_secs(30)),
            _ => RecoveryAction::Stop,
        }
    }

    async fn on_connect(
        &self,
        packets: Sender<Vec<Packet>>,
        output: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        context.write().await.insert(Maintenance {
            packets,
            output,
            next_tick: Instant::now(),
        });
        Ok(())
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<Session>();
        ctx.remove::<events::EventTracker>();
        ctx.remove::<Maintenance>();
    }

    async fn read_next_packet(
        &self,
        rx: &mut dyn TransportRead,
        reader: &mut dyn BytesRead,
        buffer: &mut Vec<u8>,
        context: &SharedContext,
    ) -> Result<Packet, AttemptError> {
        // A single read must fit a whole UDP datagram, including its SAFE header.
        buffer.resize(65536, 0);
        loop {
            let deadline = context
                .read()
                .await
                .get::<Maintenance>()
                .ok_or_else(|| anyhow::anyhow!("Missing Barony transport"))?
                .next_tick;
            tokio::select! {
                biased;
                _ = async {
                    if deadline > Instant::now() {
                        tokio::time::sleep_until(deadline.into()).await;
                    }
                } => {
                    let (outputs, packets, output) = {
                        let mut ctx = context.write().await;
                        let now = Instant::now();
                        let io = ctx.get_mut::<Maintenance>()
                            .ok_or_else(|| anyhow::anyhow!("Missing Barony transport"))?;
                        // Check the local retry queue twice per 100 ms retry interval.
                        io.next_tick = now + Duration::from_millis(50);
                        let packets = io.packets.clone();
                        let output = io.output.clone();
                        let session = ctx.get_mut::<Session>()
                            .ok_or_else(|| anyhow::anyhow!("Missing Barony session"))?;
                        (session.tick(now)?, packets, output)
                    };
                    if !outputs.is_empty() {
                        for item in &outputs {
                            if let HandlerOutput::Packets(batch) = item {
                                packets.send(batch.clone()).await.map_err(|_| AttemptError::Command(Echo::Drop))?;
                            }
                        }
                        let _ = output.broadcast(OrderedOutput::new(self.label(), Arc::new(outputs))).await;
                    }
                }
                result = rx.read(buffer) => {
                    let count = result.map_err(|error| match error.downcast_ref::<std::io::Error>() {
                        Some(io) => AttemptError::Disconnected(DisconnectReason::Transport(io.kind())),
                        None => AttemptError::Local(error),
                    })?;
                    let ctx = context.read().await;
                    return Ok(reader.read(&mut buffer[..count], &ctx)?);
                }
            }
        }
    }
}

// These channels belong to one connection attempt and are discarded on disconnect.
struct Maintenance {
    packets: Sender<Vec<Packet>>,
    output: async_broadcast::Sender<OrderedOutput>,
    next_tick: Instant,
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn object_source(&self) -> Option<ObjectSource> {
        Some(events::EventTracker::source())
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            // Acknowledge SAFE before HELO assigns a client slot.
            Box::new(delivery::DeliveryProcessor),
            Box::new(lobby::LobbyProcessor),
            Box::new(heartbeat::HeartbeatProcessor),
            Box::new(chat::ChatProcessor),
            Box::new(level::LevelProcessor),
            Box::new(entity::EntityProcessor),
            Box::new(movement::MovementProcessor),
            Box::new(follower::FollowerProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(effects::EffectProcessor),
            Box::new(combat::CombatProcessor),
            Box::new(inventory::InventoryProcessor),
            Box::new(chest::ChestProcessor),
            Box::new(fixture::FixtureProcessor),
            Box::new(shop::ShopProcessor),
            Box::new(particle::ParticleProcessor),
            Box::new(sound::SoundProcessor),
            // Enrich the decoded fields after the protocol handlers finish.
            Box::new(events::EventProcessor),
        ]
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}
