use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::mpsc::Sender;
use tokio::sync::{OnceCell, RwLock};
use tokio_util::sync::CancellationToken;

mod create_character;
mod game_login;
mod init;
mod ping;
mod select_character;
pub(super) mod world;

use crate::client::prelude::*;
use crate::plugins::uo::config::Config;
use crate::plugins::uo::inspection::{Catalog, Inspector};
use crate::plugins::uo::login;
use crate::plugins::uo::network::{PacketReader, PacketSerializer};

pub(super) fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<bool> {
    use crate::plugins::uo::opcodes::Opcode;
    match u8::try_from(&packet.metadata.opcode)? {
        Opcode::CHARACTER_LIST => {
            select_character::read_list(packet, config.game.version)?;
        }
        Opcode::SUPPORTED_FEATURES if packet.content.body.len() == 2 => {
            init::LegacyFeatures::unpack(packet)?;
        }
        Opcode::SUPPORTED_FEATURES => {
            init::Features::unpack(packet)?;
        }
        Opcode::LOGIN_CONFIRM => {
            init::LoginConfirm::unpack(packet)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub const PLUGIN_LABEL: &str = "uo-game";

struct InWorld;

pub struct GamePlugin {
    policy: ReconnectPolicy,
    catalog: OnceCell<Arc<Catalog>>,
}

impl GamePlugin {
    pub fn new(config: &Config) -> Self {
        Self {
            policy: config.reconnect.policy(),
            catalog: OnceCell::new(),
        }
    }
}

impl Default for GamePlugin {
    fn default() -> Self {
        let reconnect = Config::load().map(|cfg| cfg.reconnect).unwrap_or_default();
        Self {
            policy: reconnect.policy(),
            catalog: OnceCell::new(),
        }
    }
}

#[async_trait]
impl NetworkPlugin for GamePlugin {
    fn reconnect_policy(&self) -> ReconnectPolicy {
        self.policy.clone()
    }

    fn recovery_action(&self, reason: &DisconnectReason, _: u32) -> RecoveryAction {
        if reason.is_transient() {
            // Game authentication keys are single-use.
            RecoveryAction::RestartFrom(login::PLUGIN_LABEL)
        } else {
            RecoveryAction::Stop
        }
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<login::RelayKey>();
        ctx.remove::<Arc<Config>>();
        ctx.remove::<InWorld>();
        ctx.remove::<Inspector>();
    }

    async fn on_connect(
        &self,
        packet_tx: Sender<Vec<Packet>>,
        broadcast_tx: async_broadcast::Sender<OrderedOutput>,
        local_cancel: &CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        let config = Config::shared(&*context.read().await)?.clone();
        let interval = config.common.ping_interval_secs;
        let version = config.game.version;
        let catalog = self
            .catalog
            .get_or_try_init(|| {
                tokio::task::spawn_blocking(move || Arc::new(Catalog::installed(version)))
            })
            .await?;
        context
            .write()
            .await
            .insert(Inspector::new(catalog.clone()));
        ping::start(
            interval,
            packet_tx,
            broadcast_tx,
            local_cancel.clone(),
            context,
        );
        Ok(())
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(game_login::Builder)]
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader::game())
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(PacketSerializer)
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn protocol(&self) -> Protocol {
        Protocol::TCP
    }
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            Box::new(init::InitProcessor::default()),
            Box::new(world::WorldProcessor),
        ]
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}
