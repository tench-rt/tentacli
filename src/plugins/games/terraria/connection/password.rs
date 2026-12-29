use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use super::types::{Live, Phase};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SEND_PASSWORD)]
#[opcode(U8(Opcode::SEND_PASSWORD))]
#[bw(little)]
struct Outgoing {
    // The private wire string only reaches the TCP send queue.
    password: Text,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        _: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        if live.phase != Phase::Hello || live.config.password.is_empty() {
            return Ok(super::types::reject(
                "Server requires a password in terraria/connection.toml",
            ));
        }
        live.phase = Phase::Password;
        let mut reply = Outgoing {
            password: Text(live.config.password.clone()),
        }
        .pack()?;
        let encoded = std::mem::take(&mut reply.content.body);
        reply.set_offset_info(Default::default());
        reply.set_json(r#"{"password":"<redacted>"}"#.into());
        reply.set_encoded_body(encoded);
        Ok(vec![HandlerOutput::Packets(vec![reply])])
    }
}
