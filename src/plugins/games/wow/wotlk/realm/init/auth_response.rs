use async_trait::async_trait;
use binrw::BinRead;
use std::io::Cursor;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::enum_field;
use crate::plugins::games::wow::wotlk::{config::Reconnect, login};

fn status(code: u8) -> AuthResponse {
    // All byte values are represented, including unknown server extensions.
    AuthResponse::read_le(&mut Cursor::new([code])).expect("one status byte")
}

pub(super) fn accepted(packet: &Packet) -> bool {
    packet
        .content
        .body
        .first()
        .is_some_and(|code| status(*code) == AuthResponse::Ok)
}

pub(crate) fn recovery(code: u32, failures: u32, config: &Reconnect) -> RecoveryAction {
    use AuthResponse::*;

    let Some(response) = u8::try_from(code).ok().map(status) else {
        return RecoveryAction::Stop;
    };
    match response {
        Unavailable | SystemError | SessionExpired | ServerShuttingDown | LoginServerNotFound
        | DbBusy => RecoveryAction::RestartFrom(login::PLUGIN_LABEL),
        AlreadyLoggingIn | AlreadyOnline if failures <= config.max_already_online_retries => {
            RecoveryAction::RestartFrom(login::PLUGIN_LABEL)
        }
        _ => RecoveryAction::Stop,
    }
}

pub struct Handler;
#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let Some(&code) = packet.content.body.first() else {
            return Ok(vec![HandlerOutput::Requests(vec![Request::Drop(
                super::super::PLUGIN_LABEL,
            )])]);
        };
        let request = match status(code) {
            AuthResponse::WaitQueue => Request::PauseInitialization,
            AuthResponse::Ok => Request::ResumeInitialization,
            _ => Request::Disconnect(code.into()),
        };
        Ok(vec![HandlerOutput::Requests(vec![request])])
    }
}

enum_field! {
    pub enum AuthResponse: u8 {
        Ok = 0x0C,
        Failed = 0x0D,
        Reject = 0x0E,
        BadServerProof = 0x0F,
        Unavailable = 0x10,
        SystemError = 0x11,
        BillingError = 0x12,
        BillingExpired = 0x13,
        VersionMismatch = 0x14,
        UnknownAccount = 0x15,
        IncorrectPassword = 0x16,
        SessionExpired = 0x17,
        ServerShuttingDown = 0x18,
        AlreadyLoggingIn = 0x19,
        LoginServerNotFound = 0x1A,
        WaitQueue = 0x1B,
        Banned = 0x1C,
        AlreadyOnline = 0x1D,
        NoTime = 0x1E,
        DbBusy = 0x1F,
        Suspended = 0x20,
        ParentalControl = 0x21,
        LockedEnforced = 0x22,
    }
}
