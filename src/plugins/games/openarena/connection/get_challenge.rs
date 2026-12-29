use async_trait::async_trait;
use serde_json::json;

use super::types::field;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::openarena::Session;
use crate::plugins::games::openarena::opcodes::ConnectionlessOpcode as Opcode;

pub(in crate::plugins::games::openarena) struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: SharedContext) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = context.read().await;
        let session = Session::get(&ctx)?;
        let mut packet = Packet::default();
        packet.set_type(PacketType::Outgoing);
        packet.set_opcode(PacketOpcode::Text(Opcode::GET_CHALLENGE.into()));
        packet.set_packet_name("GET_CHALLENGE".into());
        // OpenArena uses the master game name of the original engine.
        // The server echoes this signed decimal nonce in challengeResponse. Both ends compare
        // its original 32-bit pattern.
        let challenge = (session.nonce as i32).to_string();
        let game = "Quake3Arena";
        packet.set_body(format!("{challenge} {game}").into_bytes());
        packet.set_packet_size(4 + Opcode::GET_CHALLENGE.len() + 1 + packet.content.body.len());
        field(&mut packet, "client_challenge", 0, challenge.len());
        field(&mut packet, "game", challenge.len() + 1, game.len());
        packet.set_json(serialize_packet_json(
            &json!({"client_challenge": session.nonce as i32, "game": game}),
        )?);
        Ok(vec![HandlerOutput::Packets(vec![packet])])
    }
}
