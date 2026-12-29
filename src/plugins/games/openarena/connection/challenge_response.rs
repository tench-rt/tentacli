use async_trait::async_trait;
use serde_json::json;

use super::types::{Response, field};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::openarena::opcodes::ConnectionlessOpcode as Opcode;
use crate::plugins::games::openarena::{Phase, Session};

fn connect(session: &Session) -> anyhow::Result<Packet> {
    let game = &session.config.game;
    let mut packet = Packet::default();
    packet.set_type(PacketType::Outgoing);
    packet.set_opcode(PacketOpcode::Text(Opcode::CONNECT.into()));
    packet.set_packet_name("CONNECT".into());
    let connection = &session.config.connection;
    let mut info = json!({
        // Wire version and client-chosen channel ID. qport stays stable across UDP source
        // port changes.
        "protocol": game.protocol,
        "qport": session.qport,
        // Echo the server challenge here. The earlier client nonce has served its purpose.
        "challenge": session.challenge as i32,
        "name": game.name,
        "team": "spectator",
        // Requested bytes per second and snapshots per second. The server may cap both.
        "rate": 25000,
        "snaps": 20,
        // Keep the byte ranges of private values in the inspector. connect_payload fills them
        // only when writing the packet.
        "cl_guid": "*".repeat(connection.guid.len()),
    });
    if !connection.password.is_empty() {
        info["password"] = "*".repeat(connection.password.len()).into();
    }
    let mut body = String::from("\"");
    for (name, value) in info.as_object().unwrap() {
        body.push('\\');
        body.push_str(name);
        body.push('\\');
        let offset = body.len();
        if let Some(value) = value.as_str() {
            body.push_str(value);
        } else {
            body.push_str(&value.to_string());
        }
        field(&mut packet, name, offset, body.len() - offset);
    }
    body.push('"');
    packet.set_body(body.into_bytes());
    // CONNECT carries adaptive Huffman userinfo. The view keeps its redactions.
    packet.metadata.decompressed = true;
    packet.set_packet_size(
        12 + crate::plugins::games::openarena::network::connect_payload(&packet, session)?.len(),
    );
    packet.set_json(serialize_packet_json(&info)?);
    Ok(packet)
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut session = Session::get(&*context.read().await)?.clone();
        let response = Response::read(packet)?;
        if session.phase != Phase::Challenge {
            return Ok(vec![]);
        }
        if response
            .client_challenge
            .is_some_and(|nonce| nonce as u32 != session.nonce)
            || (!session.config.game.legacy && response.client_challenge.is_none())
        {
            return Ok(vec![]);
        }
        if !session.config.game.legacy
            && response.protocol.map(|v| v as u32) != Some(session.config.game.protocol.into())
        {
            return Ok(
                session.reject("Server does not advertise modern ioquake3 protocol 71".into())
            );
        }
        session.challenge = response
            .challenge
            .ok_or_else(|| anyhow::anyhow!("Missing server challenge"))?
            as u32;
        session.phase = Phase::Connecting;
        let reply = connect(&session)?;
        Ok(session.outputs(reply, false))
    }
}
