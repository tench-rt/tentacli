use async_trait::async_trait;
use std::sync::{Arc, Mutex};

mod check_proof_error;
pub(super) use check_proof_error::Codes;
pub mod login_challenge;
pub mod login_proof;
mod request_realmlist;
pub mod select_realm;
pub mod validate_proof;

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::login::srp::Srp;
use crate::plugins::games::wow::wotlk::opcodes::Opcode;

#[derive(Default)]
pub struct AuthProcessor {
    srp: Arc<Mutex<Srp>>,
}

#[async_trait]
impl Processor for AuthProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let opcode: u8 = opcode.try_into()?;

        Ok(match opcode {
            Opcode::LOGIN_CHALLENGE => vec![
                Box::new(check_proof_error::Handler),
                Box::new(login_proof::Handler {
                    srp: self.srp.clone(),
                }),
            ],
            Opcode::LOGIN_PROOF => vec![
                Box::new(check_proof_error::Handler),
                Box::new(validate_proof::Handler {
                    srp: self.srp.clone(),
                }),
                Box::new(request_realmlist::Handler),
            ],
            Opcode::REALM_LIST => vec![Box::new(select_realm::Handler)],
            _ => vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::RwLock;

    #[tokio::test]
    async fn invalid_server_proof_never_publishes_a_key_or_requests_realms() {
        let mut processor = AuthProcessor::default();
        processor.srp.lock().unwrap().calculate_proof("test");
        let ctx = Arc::new(RwLock::new(CtxMap::default()));
        let mut packet = Packet::default();
        packet.set_opcode(PacketOpcode::U8(Opcode::LOGIN_PROOF));
        packet.set_body(vec![0; 31]);
        let output = processor
            .process(&mut packet, ctx.clone())
            .await
            .unwrap()
            .unwrap();
        assert!(
            matches!(&output[..], [HandlerOutput::Messages(_), HandlerOutput::Requests(r)]
            if matches!(r[..], [Request::Disconnect(super::super::INVALID_PROOF)]))
        );
        assert!(ctx.read().await.get::<validate_proof::Secret>().is_none());
    }
}
