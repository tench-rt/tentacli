use async_trait::async_trait;
use std::sync::{Arc, OnceLock};
use tokio::sync::RwLock;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::{Config, Reconnect};
use crate::plugins::games::uo::inspection::CatalogLoad;
use crate::plugins::games::uo::network::{PacketReader, PacketSerializer};
use crate::plugins::games::uo::opcodes::Opcode;

mod account_login;
mod login_reject;
mod popup_message;
mod select_server;
mod server_relay;
mod types;

pub const PLUGIN_LABEL: &str = "uo-login";

pub(super) struct RelayKey(pub [u8; 4]);

#[derive(Default)]
pub struct LoginPlugin {
    config: OnceLock<Arc<Config>>,
}

impl LoginPlugin {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        config.validate()?;
        Ok(Self {
            config: OnceLock::from(Arc::new(config)),
        })
    }

    // Keep the address and credentials from the same configuration snapshot.
    fn config(&self) -> anyhow::Result<&Arc<Config>> {
        if let Some(config) = self.config.get() {
            return Ok(config);
        }
        let config = Config::load()?;
        Ok(self.config.get_or_init(|| Arc::new(config)))
    }
}

#[async_trait]
impl NetworkPlugin for LoginPlugin {
    fn reconnect_policy(&self) -> ReconnectPolicy {
        self.config()
            .map(|config| config.reconnect.policy())
            .unwrap_or_else(|_| Reconnect::default().policy())
    }

    fn on_disconnect(&self, reason: &DisconnectReason, ctx: &mut CtxMap) {
        // A successful relay hands the config and key to the game connection.
        if *reason != DisconnectReason::Requested || ctx.get::<RelayKey>().is_none() {
            ctx.remove::<RelayKey>();
            ctx.remove::<Arc<Config>>();
        }
    }

    async fn on_connect(
        &self,
        _: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        let config = self.config()?;
        let mut ctx = context.write().await;
        CatalogLoad::start(&mut ctx, config.game.version);
        ctx.insert(config.clone());
        Ok(())
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(account_login::Builder)]
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader::default())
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

    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        Ok(Some(self.config()?.connection.host.clone()))
    }
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        // Shards can send game data before the relay. Decode it without
        // running game login actions such as character selection.
        let mut processors: Vec<Box<dyn Processor>> = vec![Box::new(AuthProcessor)];
        processors.extend(super::game::passive_processors());
        processors
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<bool> {
    match u8::try_from(&packet.metadata.opcode)? {
        Opcode::SERVER_LIST => {
            select_server::Incoming::unpack(packet)?;
        }
        Opcode::SERVER_RELAY => {
            server_relay::unpack(packet)?;
        }
        Opcode::LOGIN_REJECT | Opcode::POPUP_MESSAGE => {
            types::LoginResponse::unpack(packet)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

struct AuthProcessor;

impl Processor for AuthProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(handlers(u8::try_from(opcode)?, false))
    }
}

// A relay or server list arriving on the game socket must be inspected
// and redacted without selecting a shard or opening another connection.
pub(super) fn handlers(opcode: u8, preview: bool) -> Vec<Box<dyn PacketHandler>> {
    match opcode {
        Opcode::SERVER_LIST => vec![Box::new(select_server::Handler { preview })],
        Opcode::SERVER_RELAY => vec![Box::new(server_relay::Handler { preview })],
        Opcode::LOGIN_REJECT => vec![Box::new(login_reject::Handler)],
        Opcode::POPUP_MESSAGE => vec![Box::new(popup_message::Handler)],
        _ => vec![],
    }
}
