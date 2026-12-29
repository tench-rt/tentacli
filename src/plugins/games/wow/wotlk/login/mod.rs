use async_trait::async_trait;
use std::time::Duration;

mod auth;
mod network;
mod srp;

use crate::client::{
    BytesRead, ConfigParser, CtxMap, DisconnectReason, NetworkPlugin, OutputBuilder, Processor,
    ProcessorPlugin, Protocol, ReconnectPolicy, RecoveryAction, Serializer, ServerLabel,
};
use crate::plugins::games::wow::wotlk::config::{Config, Reconnect};
use crate::plugins::games::wow::wotlk::login::auth::{AuthProcessor, login_challenge};
use crate::plugins::games::wow::wotlk::login::network::{PacketReader, PacketSerializer};
pub use auth::select_realm::ServerId;
pub use auth::validate_proof::Secret;

pub(super) const PLUGIN_LABEL: &str = "login";
// Local verification failure, outside the range of server status bytes.
const INVALID_PROOF: u32 = 0x100;

#[derive(Default)]
pub struct LoginPlugin;
#[async_trait]
impl NetworkPlugin for LoginPlugin {
    fn reconnect_policy(&self) -> ReconnectPolicy {
        Reconnect::load().policy()
    }

    fn recovery_action(&self, reason: &DisconnectReason, failures: u32) -> RecoveryAction {
        match reason {
            DisconnectReason::Protocol(code) => login_recovery(*code, failures, &Reconnect::load()),
            reason if reason.is_transient() => RecoveryAction::Retry,
            _ => RecoveryAction::Stop,
        }
    }

    fn on_disconnect(&self, reason: &DisconnectReason, ctx: &mut CtxMap) {
        // The normal handoff explicitly drops login after setting the world credentials.
        if *reason != DisconnectReason::Requested {
            ctx.remove::<Secret>();
            ctx.remove::<ServerId>();
        }
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![Box::new(login_challenge::Builder)]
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
        Protocol::TCP
    }

    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        let config: Config = ConfigParser::parse_from_file("wow/wotlk/connection.toml")?;
        if let Some(connection) = config.connection {
            Ok(Some(connection.host))
        } else {
            Ok(None)
        }
    }
}

fn login_recovery(code: u32, failures: u32, config: &Reconnect) -> RecoveryAction {
    use auth::Codes;

    if code == u32::from(Codes::FAILED_DB_BUSY) {
        return RecoveryAction::RetryAfter(Duration::from_secs(config.db_busy_delay_secs));
    }
    let limit = if code == INVALID_PROOF {
        config.max_invalid_proof_retries
    } else if code == u32::from(Codes::FAILED_ALREADY_ONLINE) {
        config.max_already_online_retries
    } else {
        return RecoveryAction::Stop;
    };
    if failures <= limit {
        RecoveryAction::Retry
    } else {
        RecoveryAction::Stop
    }
}

#[derive(Default)]
pub struct Processors;
impl ProcessorPlugin for Processors {
    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![Box::new(AuthProcessor::default())]
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{HandlerOutput, Request};
    use crate::plugins::games::wow::wotlk::opcodes::Opcode;
    use std::sync::Arc;
    use tokio::sync::RwLock;

    #[tokio::test]
    async fn short_rejections_do_not_run_success_handlers() {
        let ctx = Arc::new(RwLock::new(CtxMap::default()));
        for mut bytes in [
            vec![Opcode::LOGIN_CHALLENGE, 0, auth::Codes::FAILED_BANNED],
            vec![Opcode::LOGIN_PROOF, auth::Codes::FAILED_INCORRECT_PASSWORD],
        ] {
            let code = u32::from(*bytes.last().unwrap());
            let mut reader = PacketReader;
            let len = bytes.len();
            let partial = reader
                .read(&mut bytes[..len - 1], &CtxMap::default())
                .err()
                .unwrap();
            assert!(reader.is_incomplete(&partial));
            let mut packet = reader.read(&mut bytes, &CtxMap::default()).unwrap();
            let outputs = AuthProcessor::default()
                .process(&mut packet, ctx.clone())
                .await
                .unwrap()
                .unwrap();
            assert!(
                matches!(&outputs[..], [HandlerOutput::Messages(_), HandlerOutput::Requests(r)]
                if matches!(r[..], [Request::Disconnect(c)] if c == code))
            );
            assert_eq!(
                LoginPlugin.recovery_action(&DisconnectReason::Protocol(code), 1),
                RecoveryAction::Stop
            );
            assert!(ctx.read().await.get::<Secret>().is_none());
        }
    }

    #[test]
    fn bounded_proof_retry_and_permanent_refusal_are_distinct() {
        let action = |code, failures| login_recovery(code, failures, &Reconnect::default());
        for code in [INVALID_PROOF, auth::Codes::FAILED_ALREADY_ONLINE.into()] {
            assert_eq!(action(code, 3), RecoveryAction::Retry);
            assert_eq!(action(code, 4), RecoveryAction::Stop);
        }
        assert_eq!(
            action(auth::Codes::FAILED_DB_BUSY.into(), 1),
            RecoveryAction::RetryAfter(Duration::from_secs(60))
        );
        assert_eq!(action(0xff, 1), RecoveryAction::Stop);
        let config = Reconnect {
            max_invalid_proof_retries: 0,
            max_already_online_retries: 5,
            db_busy_delay_secs: 17,
            ..Default::default()
        };
        assert_eq!(
            login_recovery(INVALID_PROOF, 1, &config),
            RecoveryAction::Stop
        );
        assert_eq!(
            login_recovery(auth::Codes::FAILED_ALREADY_ONLINE.into(), 5, &config),
            RecoveryAction::Retry
        );
        assert_eq!(
            login_recovery(auth::Codes::FAILED_DB_BUSY.into(), 1, &config),
            RecoveryAction::RetryAfter(Duration::from_secs(17))
        );
    }
}
