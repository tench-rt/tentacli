use super::config::Reconnect;
use super::login;
use async_trait::async_trait;

mod chat;
mod gameplay;
mod init;
mod network;
pub mod object;
mod player;
mod rc4;
mod spell;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::chat::ChatProcessor;
use crate::plugins::games::wow::wotlk::realm::init::InitProcessor;
use crate::plugins::games::wow::wotlk::realm::network::{PacketReader, PacketSerializer};
use crate::plugins::games::wow::wotlk::realm::object::ObjectProcessor;
use crate::plugins::games::wow::wotlk::realm::player::PlayerProcessor;

pub const PLUGIN_LABEL: &str = "world";

#[derive(Default)]
pub struct RealmPlugin;
#[async_trait]
impl NetworkPlugin for RealmPlugin {
    #[cfg(any(feature = "recording", feature = "replay"))]
    fn session_profile(&self) -> Option<SessionProfile> {
        Some(SessionProfile {
            config: "wow/wotlk/connection.toml",
            start_at: "SMSG_LOGIN_VERIFY_WORLD",
            allowed: |packet| {
                use super::opcodes::Opcode;
                // World authentication also carries the account name and proof.
                !matches!(
                    packet.metadata.opcode,
                    PacketOpcode::U16(
                        Opcode::SMSG_AUTH_CHALLENGE
                            | Opcode::SMSG_AUTH_RESPONSE
                            | Opcode::SMSG_AUTH_SRP6_RESPONSE
                            | Opcode::SMSG_CHAR_ENUM
                            | Opcode::SMSG_UPDATE_ACCOUNT_DATA
                    ) | PacketOpcode::U32(
                        Opcode::CMSG_AUTH_SESSION
                            | Opcode::CMSG_AUTH_CONTINUED_SESSION
                            | Opcode::CMSG_AUTH_SRP6_BEGIN
                            | Opcode::CMSG_AUTH_SRP6_PROOF
                            | Opcode::CMSG_AUTH_SRP6_RECODE
                            | Opcode::CMSG_UPDATE_ACCOUNT_DATA
                    )
                )
            },
            restore: |data, ctx| {
                anyhow::ensure!(data.is_empty(), "Unexpected WoW session data");
                ctx.insert(init::IsLogged(true));
                Ok(())
            },
            ..Default::default()
        })
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        Reconnect::load().policy()
    }

    fn recovery_action(&self, reason: &DisconnectReason, failures: u32) -> RecoveryAction {
        match reason {
            DisconnectReason::Protocol(code) => {
                init::auth_response::recovery(*code, failures, &Reconnect::load())
            }
            reason if reason.is_transient() => RecoveryAction::RestartFrom(login::PLUGIN_LABEL),
            _ => RecoveryAction::Stop,
        }
    }

    fn on_disconnect(&self, _: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<login::Secret>();
        ctx.remove::<login::ServerId>();
        ctx.remove::<init::IsLogged>();
        ctx.remove::<object::ObjectMap>();
        ctx.remove::<object::ObjectLifecycleRegistry>();
        ctx.remove::<object::ObjectNameRegistry>();
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(PacketReader::default())
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(PacketSerializer::default())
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
        Some(gameplay::collect)
    }

    fn object_lookup(&self) -> Option<ObjectLookup> {
        Some(object::lookup)
    }

    fn object_source(&self) -> Option<ObjectSource> {
        Some(object::source())
    }

    #[allow(clippy::default_constructed_unit_structs)]
    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            Box::new(InitProcessor::default()),
            Box::new(ObjectProcessor::default()),
            Box::new(ChatProcessor::default()),
            Box::new(PlayerProcessor::default()),
            Box::new(gameplay::GameplayProcessor),
        ]
    }

    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::wow::wotlk::opcodes::Opcode;
    use std::sync::Arc;
    use tokio::sync::RwLock;

    #[tokio::test]
    async fn activity_keeps_names_known_when_the_attack_arrived() -> anyhow::Result<()> {
        let ctx = Arc::new(RwLock::new(CtxMap::default()));
        let mut names = object::ObjectNameRegistry::default();
        names.resolve_player(object::PackedGuid(42), "Alder".into(), String::new());
        ctx.write().await.insert(names);
        let mut packet = Packet::default();
        packet.set_opcode(Opcode::SMSG_ATTACKSTART.into());
        packet.set_body([42u64.to_le_bytes(), 7u64.to_le_bytes()].concat());
        gameplay::GameplayProcessor
            .process(&mut packet, ctx.clone())
            .await?;
        ctx.write().await.remove::<object::ObjectNameRegistry>();
        let event = &Processors.activity_source().unwrap()(&packet).events[0];
        assert!(event.text.contains("Alder"));
        assert_eq!(event.objects, [42, 7]);
        assert_eq!(packet.field_bits(&event.path), Some(64..128));
        assert!(packet.field_bits("object_names/42").is_none());
        Ok(())
    }

    #[tokio::test]
    async fn realm_queue_pauses_initialization_until_admission() {
        let ctx = Arc::new(RwLock::new(CtxMap::default()));
        let mut processor = InitProcessor::default();
        let mut packet = Packet::default();
        packet.set_opcode(PacketOpcode::U16(Opcode::SMSG_AUTH_RESPONSE));

        // The first queue response includes billing details. Position updates do not.
        for size in [16, 6] {
            let mut body = vec![0; size];
            body[0] = 0x1B;
            body[size - 5] = 1;
            packet.set_body(body);
            let output = processor
                .process(&mut packet, ctx.clone())
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(&output[..], [HandlerOutput::Requests(r)]
                if matches!(r[..], [Request::PauseInitialization])));
        }

        packet.set_body(vec![0x0C]);
        let output = processor.process(&mut packet, ctx).await.unwrap().unwrap();
        assert!(matches!(&output[..], [
            HandlerOutput::Requests(r),
            HandlerOutput::Packets(account),
            HandlerOutput::Packets(characters),
        ] if matches!(r[..], [Request::ResumeInitialization])
            && matches!(account[0].metadata.opcode, PacketOpcode::U32(Opcode::CMSG_READY_FOR_ACCOUNT_DATA_TIMES))
            && matches!(characters[0].metadata.opcode, PacketOpcode::U32(Opcode::CMSG_CHAR_ENUM))));
    }

    #[tokio::test]
    async fn auth_rejection_cannot_request_characters() {
        for (code, action) in [
            (0x1C, RecoveryAction::Stop),
            (0x17, RecoveryAction::RestartFrom(login::PLUGIN_LABEL)),
        ] {
            let mut packet = Packet::default();
            packet.set_opcode(PacketOpcode::U16(Opcode::SMSG_AUTH_RESPONSE));
            packet.set_body(vec![code]);
            let ctx = Arc::new(RwLock::new(CtxMap::default()));
            let output = InitProcessor::default()
                .process(&mut packet, ctx)
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(&output[..], [HandlerOutput::Requests(r)]
                if matches!(r[..], [Request::Disconnect(c)] if c == u32::from(code))));
            assert_eq!(
                RealmPlugin.recovery_action(&DisconnectReason::Protocol(code.into()), 1),
                action
            );
        }
    }

    #[test]
    fn session_loss_clears_only_owned_state_and_replay_stays_stopped() {
        let mut ctx = CtxMap::default();
        ObjectProcessor.init(&mut ctx).unwrap();
        ctx.insert(login::Secret(vec![1]));
        ctx.insert(login::ServerId(1));
        ctx.insert(init::IsLogged(true));
        ctx.insert(42u32);

        let reason = DisconnectReason::PeerClosed;
        RealmPlugin.on_disconnect(&reason, &mut ctx);
        assert!(ctx.get::<login::Secret>().is_none());
        assert!(ctx.get::<login::ServerId>().is_none());
        assert!(ctx.get::<init::IsLogged>().is_none());
        assert!(object::objects(&ctx).is_none());
        assert!(object::object_lifecycle(&ctx).is_none());
        assert!(object::object_names(&ctx).is_none());
        assert_eq!(ctx.get::<u32>(), Some(&42));
        assert_eq!(
            RealmPlugin.recovery_action(&reason, 1),
            RecoveryAction::RestartFrom(login::PLUGIN_LABEL)
        );
        assert_eq!(
            OutgoingPolicy::<RealmPlugin, false>::default().recovery_action(&reason, 1),
            RecoveryAction::Stop
        );
    }
}
