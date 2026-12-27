use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;

use super::{Phase, Session};

pub struct Builder;

#[async_trait]
impl OutputBuilder for Builder {
    async fn build(&mut self, context: Arc<RwLock<CtxMap>>) -> anyhow::Result<Vec<HandlerOutput>> {
        let ctx = context.read().await;
        let session = Session::get(&ctx)?;
        let mut packet = Packet::default();
        packet.set_type(PacketType::Outgoing);
        packet.set_opcode(PacketOpcode::Text("getchallenge".into()));
        packet.set_packet_name("GET_CHALLENGE".into());
        // OpenArena uses the master game name of the original engine.
        let challenge = (session.nonce as i32).to_string();
        let game = "Quake3Arena";
        packet.set_body(format!("{challenge} {game}").into_bytes());
        packet.set_packet_size(4 + "getchallenge ".len() + packet.content.body.len());
        field(&mut packet, "client_challenge", 0, challenge.len());
        field(&mut packet, "game", challenge.len() + 1, game.len());
        packet.set_json(serialize_packet_json(
            &json!({"client_challenge": session.nonce as i32, "game": game}),
        )?);
        Ok(vec![HandlerOutput::Packets(vec![packet])])
    }
}

fn field(packet: &mut Packet, key: &str, offset: usize, size: usize) {
    if size == 0 {
        return;
    }
    packet
        .metadata
        .offsets_info
        .insert(key.into(), MetadataValue { offset, size });
}

fn connect(session: &Session) -> anyhow::Result<Packet> {
    let game = &session.config.game;
    let mut packet = Packet::default();
    packet.set_type(PacketType::Outgoing);
    packet.set_opcode(PacketOpcode::Text("connect".into()));
    packet.set_packet_name("CONNECT".into());
    let connection = &session.config.connection;
    let mut info = json!({
        "protocol": game.protocol,
        "qport": session.qport,
        "challenge": session.challenge as i32,
        "name": game.name,
        "team": "spectator",
        "rate": 25000,
        "snaps": 20,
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
    packet.set_packet_size(12 + super::network::connect_payload(&packet, session)?.len());
    packet.set_json(serialize_packet_json(&info)?);
    Ok(packet)
}

pub struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut session = Session::get(&*context.read().await)?.clone();
        let text = String::from_utf8_lossy(&packet.content.body)
            .trim_end_matches('\0')
            .to_owned();
        let mut data = json!({});
        let command = match &packet.metadata.opcode {
            PacketOpcode::Text(s) => s.clone(),
            _ => return Ok(vec![]),
        };
        let challenge = command == "challengeresponse";
        if challenge || command == "connectresponse" {
            let mut cursor = 0;
            for (key, part) in ["challenge", "client_challenge", "protocol"]
                .into_iter()
                .zip(text.split_ascii_whitespace())
            {
                let start = cursor + text[cursor..].find(part).unwrap();
                let value = part.parse::<i32>()?;
                data[key] = value.into();
                field(packet, key, start, part.len());
                cursor = start + part.len();
            }
            packet.set_json(serialize_packet_json(&data)?);
            let number = |name: &str| data[name].as_i64().map(|n| n as u32);
            if challenge && session.phase == Phase::Challenge {
                // Older servers only return the server challenge.
                if number("client_challenge").is_some_and(|nonce| nonce != session.nonce)
                    || (!session.config.game.legacy && number("client_challenge").is_none())
                {
                    return Ok(vec![]);
                }
                if !session.config.game.legacy
                    && number("protocol") != Some(session.config.game.protocol.into())
                {
                    return Ok(session
                        .reject("Server does not advertise modern ioquake3 protocol 71".into()));
                }
                session.challenge = number("challenge")
                    .ok_or_else(|| anyhow::anyhow!("Missing server challenge"))?;
                session.phase = Phase::Connecting;
                let reply = connect(&session)?;
                return Ok(session.outputs(reply, false));
            }
            if !challenge && session.phase == Phase::Connecting {
                if number("challenge").is_some_and(|c| c != session.challenge)
                    || (!session.config.game.legacy && number("challenge").is_none())
                {
                    return Ok(vec![]);
                }
                session.phase = Phase::Connected;
                let reply = session.reply(false)?;
                return Ok(session.outputs(reply, false));
            }
        } else {
            let printable: String = text
                .chars()
                .filter(|ch| !ch.is_control() || *ch == '\n')
                .collect();
            data["text"] = Value::String(printable.clone());
            let size = packet.content.body.len();
            field(packet, "text", 0, size);
            packet.set_json(serialize_packet_json(&data)?);
            if !session.connected() && matches!(command.as_str(), "print" | "disconnect") {
                return Ok(session.reject(format!("OpenArena: {}", printable.trim())));
            }
        }
        Ok(vec![])
    }
}
