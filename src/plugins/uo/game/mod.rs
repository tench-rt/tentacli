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

// ClassicUO starts character creation (0x00/0xF8) and selection (0x5D)
// with four ED bytes. ServUO reads them without checking the value.
const CHARACTER_MARKER: u32 = 0xEDED_EDED;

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
        let inspector = Inspector::new(catalog.clone());
        context.write().await.insert(inspector);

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
    fn object_source(&self) -> Option<ObjectSource> {
        Some(Inspector::source())
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::uo::opcodes::Opcode;

    #[tokio::test]
    async fn login_complete_sets_world_state_before_ready_and_disconnect_clears_it() {
        let config: Config = toml::from_str(include_str!("../connection.toml")).unwrap();
        let plugin = GamePlugin::new(&config);
        let mut ctx = CtxMap::default();
        ctx.insert(Arc::new(config));
        ctx.insert(Inspector::default());
        ctx.insert(42u32);
        let context = Arc::new(RwLock::new(ctx));
        let mut packet = Packet::default();
        packet.set_opcode(PacketOpcode::U8(Opcode::LOGIN_COMPLETE));
        let mut outputs = init::InitProcessor::default()
            .process(&mut packet, context.clone())
            .await
            .unwrap()
            .unwrap();
        let [
            HandlerOutput::Requests(update),
            HandlerOutput::Requests(ready),
            ..,
        ] = outputs.as_mut_slice()
        else {
            panic!("Expected a context update followed by Ready");
        };
        assert!(matches!(ready[..], [Request::Ready]));
        let [Request::SetContext(callback)] = update.as_mut_slice() else {
            panic!("Expected SetContext");
        };
        let mut ctx = context.write().await;
        assert!(ctx.get::<InWorld>().is_none());
        callback.take().unwrap()(&mut ctx);
        assert!(ctx.get::<InWorld>().is_some());

        plugin.on_disconnect(&DisconnectReason::Requested, &mut ctx);
        assert!(ctx.get::<InWorld>().is_none());
        assert!(ctx.get::<Inspector>().is_none());
        assert!(ctx.get::<Arc<Config>>().is_none());
        assert_eq!(ctx.get::<u32>(), Some(&42));
    }
}
