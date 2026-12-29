use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

mod activity;
mod books;
mod character;
mod chat;
mod combat;
mod compression;
mod dialog;
mod editing;
mod effects;
mod environment;
mod extension;
mod init;
mod item;
mod map;
mod mobile;
mod movement;
#[cfg(test)]
mod processor_tests;
mod processors;
mod requests;
mod resource;
mod session;
mod skills;
mod sound;
mod support;
mod timing;
mod trade;
mod types;

pub(super) use processors::shared_fields;
pub(super) use requests::request_fields;

use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
#[cfg(any(feature = "recording", feature = "replay"))]
use crate::plugins::games::uo::inspection::Catalog;
use crate::plugins::games::uo::inspection::{CatalogLoad, Inspector};
use crate::plugins::games::uo::login;
use crate::plugins::games::uo::network::{PacketReader, PacketSerializer};

pub(super) fn passive_processors() -> Vec<Box<dyn Processor>> {
    let mut processors = processors::incoming();
    processors.push(Box::new(init::PreviewProcessor));
    processors
}

pub(super) fn inspect(packet: &mut Packet, config: &Config) -> anyhow::Result<()> {
    if !init::inspect(packet, config)? {
        processors::inspect(packet, config)?;
    }
    Ok(())
}

// The other server can repeat login metadata. Preserve the same field ranges
// without executing the actions reserved for the active connection.
pub(super) async fn preview(
    packet: &mut Packet,
    context: crate::client::SharedContext,
) -> anyhow::Result<Vec<HandlerOutput>> {
    let config = Config::shared(&*context.read().await)?.clone();
    super::protocol::inspect_incoming(packet, &config)?;
    processors::observe(packet, context, &config).await
}

pub const PLUGIN_LABEL: &str = "uo-game";

// ClassicUO starts character creation (0x00/0xF8) and selection (0x5D)
// with four ED bytes. ServUO reads them without checking the value.
const CHARACTER_MARKER: u32 = 0xEDED_EDED;

struct InWorld;

pub struct GamePlugin {
    policy: ReconnectPolicy,
}

impl GamePlugin {
    pub fn new(config: &Config) -> Self {
        Self {
            policy: config.reconnect.policy(),
        }
    }
}

impl Default for GamePlugin {
    fn default() -> Self {
        let reconnect = Config::load().map(|cfg| cfg.reconnect).unwrap_or_default();
        Self {
            policy: reconnect.policy(),
        }
    }
}

#[async_trait]
impl NetworkPlugin for GamePlugin {
    #[cfg(any(feature = "recording", feature = "replay"))]
    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: "uo/connection.toml",
            start_at: "LOGIN_CONFIRM",
            allowed: |packet| {
                use super::opcodes::Opcode;
                // Several Classic character-management packets include a password or IP.
                packet.metadata.packet_name != "GAME_SEED"
                    && !matches!(
                        packet.metadata.opcode,
                        PacketOpcode::U8(
                            Opcode::ACCOUNT_LOGIN
                                | Opcode::ACCOUNT_LOGIN_EXTENDED
                                | Opcode::GAME_LOGIN
                                | Opcode::SERVER_RELAY
                                | Opcode::LOGIN_SEED
                                | Opcode::PLAY_CHARACTER
                                | Opcode::CREATE_CHARACTER_OLD
                                | Opcode::CREATE_CHARACTER_EC
                                | Opcode::CREATE_CHARACTER
                                | Opcode::DELETE_CHARACTER
                                | Opcode::CHANGE_PASSWORD
                                | Opcode::CHARACTER_LIST
                                | Opcode::CHARACTER_LIST_UPDATE
                        )
                    )
            },
            describe: |ctx| {
                let mut data = Config::shared(ctx)?.game.version.to_vec();
                // LOGIN_CONFIRM identifies the character by serial only. Preserve the
                // selected name without recording the character list or login request.
                if let Some(name) = ctx
                    .get::<Inspector>()
                    .and_then(Inspector::selected_character)
                {
                    data.extend(name.as_bytes());
                }
                Ok(data)
            },
            restore: |data, ctx| {
                use super::config::{Connection, Game};
                let Some((&version, name)) = data.split_first_chunk::<4>() else {
                    anyhow::bail!("Missing UO version in session");
                };
                let name = std::str::from_utf8(name)?;
                ctx.insert(Arc::new(Config {
                    connection: Connection {
                        host: String::new(),
                        account_name: String::new(),
                        password: String::new(),
                        game_host: None,
                    },
                    game: Game {
                        name: String::new(),
                        version,
                        my_ip: std::net::Ipv4Addr::UNSPECIFIED,
                    },
                    common: Default::default(),
                    autoselect: Default::default(),
                    reconnect: Default::default(),
                    packet_lengths: Default::default(),
                }));
                let mut inspector = Inspector::new(Arc::new(Catalog::installed(version, false)));
                if !name.is_empty() {
                    inspector.select_character(name.to_owned());
                }
                ctx.insert(inspector);
                Ok(())
            },
            ..Default::default()
        })
    }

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
        let interval = {
            let mut ctx = context.write().await;
            let config = Config::shared(&ctx)?.clone();
            let catalog = CatalogLoad::start(&mut ctx, config.game.version).clone();
            ctx.insert(Inspector::loading(catalog));
            config.common.ping_interval_secs
        };

        timing::start(
            interval,
            packet_tx,
            broadcast_tx,
            local_cancel.clone(),
            context,
        );
        Ok(())
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(init::Builder)]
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
    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn object_lookup(&self) -> Option<ObjectLookup> {
        Some(Inspector::lookup)
    }

    fn object_source(&self) -> Option<ObjectSource> {
        Some(Inspector::source())
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        let mut processors: Vec<Box<dyn Processor>> =
            vec![Box::new(init::InitProcessor::default())];
        processors.extend(processors::incoming());
        processors.push(Box::new(requests::RequestProcessor));
        processors
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::uo::opcodes::Opcode;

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
