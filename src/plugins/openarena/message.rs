use anyhow::{Result, ensure};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;

use super::decode::{Decoder, message_end};
use super::huffman::Reader;
use super::network::apply_mask;
use super::opcodes::ServerOpcode as Opcode;
use super::world::{self, info};
use super::{Session, pure, snapshot};

pub struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> Result<Vec<HandlerOutput>> {
        // Commit a complete datagram atomically. A truncated update cannot alter
        // the delta base or advance the reliable command acknowledgements.
        let mut session = Session::get(&*context.read().await)?.clone();
        let was_ready = !session.snapshots.is_empty();
        let (message, mut data) = parse(packet, &mut session)?;
        let rejection = message.prepare(&mut session, &mut data).await;
        packet.set_json(data.to_string());
        if session.phase == super::Phase::Replay {
            return Ok(vec![HandlerOutput::Requests(vec![session.update()])]);
        }
        if let Some(reason) = rejection? {
            return Ok(session.reject(reason));
        }
        let ready = !was_ready && !session.snapshots.is_empty();
        session.update_camera()?;
        let reply = session.reply(false)?;
        Ok(session.outputs(reply, ready))
    }
}

#[derive(Default)]
struct MessageState {
    feed: Option<u32>,
    disconnect: Option<String>,
}

impl MessageState {
    async fn prepare(self, session: &mut Session, data: &mut Value) -> Result<Option<String>> {
        if let Some(reason) = self.disconnect {
            return Ok(Some(format!("OpenArena disconnected: {reason}")));
        }
        let Some(game) = &mut session.game else {
            return Ok(None);
        };
        if info(game.player(game.client_id), "t").is_some_and(|team| team != "3") {
            return Ok(Some(
                "OpenArena server assigned a playing team instead of spectator".into(),
            ));
        }
        let Some(feed) = self.feed else {
            return Ok(None);
        };
        let state = game.clone();
        let config = session.config.clone();
        let assets =
            tokio::task::spawn_blocking(move || pure::load(&config.game, &state, feed)).await?;
        let (command, map_data) = match assets {
            Ok(assets) => assets,
            Err(error) => return Ok(Some(format!("OpenArena PK3: {error}"))),
        };
        Arc::make_mut(game).map_data = Arc::new(map_data);
        // The checksum feed follows the baselines. Only now can the first
        // packet use the same local map details as subsequent snapshots.
        game.annotate_map(data, session.snapshots.back().map(Arc::as_ref));
        if let Some(command) = command
            && session.phase != super::Phase::Replay
        {
            session.queue(command)?;
        }
        Ok(None)
    }
}

// Store a channel-independent message. Legacy datagrams refer to a command
// acknowledged on this connection, which won't be in the offline session.
pub fn normalize(body: &mut [u8], session: &Session) -> Result<()> {
    ensure!(body.len() > 4, "Missing OpenArena payload");
    if session.config.game.legacy {
        let (header, payload) = body.split_at_mut(4);
        let seq = u32::from_le_bytes(header.try_into()?);
        let ack = Reader::new(payload).peek_bits(32)?;
        let command = session.acknowledged(ack)?;
        apply_mask(payload, 4, session.challenge ^ seq, command);
    }
    Ok(())
}

fn parse(packet: &mut Packet, session: &mut Session) -> Result<(MessageState, Value)> {
    normalize(&mut packet.content.body, session)?;
    let (header, payload) = packet.content.body.split_at_mut(4);
    let seq = u32::from_le_bytes(header.try_into()?);
    let mut d = Decoder::new(payload);
    d.offsets
        .bytes
        .insert("sequence".into(), MetadataValue { offset: 0, size: 4 });
    let ack = d.number("reliable_ack", 32)?;
    if session.phase != super::Phase::Replay {
        session.acknowledged(ack)?;
    }
    ensure!(ack >= session.client_ack, "Stale reliable acknowledgement");
    session.client_ack = ack;
    session.incoming = seq;
    let mut result = MessageState::default();
    let mut data = json!({"sequence": seq, "reliable_ack": ack});
    let mut commands = Vec::new();
    let mut downloads = Vec::new();
    let mut no_ops = Vec::new();
    let mut voice = Vec::new();
    let mut main = Opcode::SVC_EOF;
    let eof = loop {
        let start = d.input.decoded.bit;
        let op = d.input.byte()?;
        match op {
            Opcode::SVC_NOP => {
                let key = format!("no_ops/{}", no_ops.len());
                no_ops.push(d.field_from(&key, start, |_| Ok("SVC_NOP"))?);
                if main == Opcode::SVC_EOF {
                    main = op;
                }
            }
            Opcode::SVC_GAMESTATE => {
                ensure!(result.feed.is_none(), "Duplicate OpenArena gamestate");
                let state =
                    d.field_from("gamestate", start, |d| snapshot::gamestate(d, session))?;
                result.feed = state["checksum_feed"].as_u64().map(|n| n as u32);
                data["gamestate"] = state;
                main = op;
            }
            Opcode::SVC_SERVER_COMMAND => {
                let key = format!("commands/{}", commands.len());
                let cmd = d.field_from(&key, start, |d| command(d, session, &mut result))?;
                commands.push(cmd);
                if matches!(main, Opcode::SVC_EOF | Opcode::SVC_NOP) {
                    main = op;
                }
            }
            Opcode::SVC_DOWNLOAD => {
                let key = format!("downloads/{}", downloads.len());
                downloads.push(d.field_from(&key, start, download)?);
                main = op;
            }
            Opcode::SVC_SNAPSHOT => {
                ensure!(
                    data.get("snapshot").is_none(),
                    "Duplicate OpenArena snapshot"
                );
                data["snapshot"] =
                    d.field_from("snapshot", start, |d| snapshot::snapshot(d, session))?;
                main = op;
            }
            Opcode::SVC_EOF => break start..d.input.decoded.bit,
            Opcode::SVC_VOIP_SPEEX | Opcode::SVC_VOIP_OPUS => {
                let key = format!("voice/{}", voice.len());
                voice.push(d.field_from(&key, start, |d| voip(d, op, start))?);
                if matches!(main, Opcode::SVC_EOF | Opcode::SVC_NOP) {
                    main = op;
                }
            }
            _ => anyhow::bail!("Unknown server opcode {op} at bit {}", d.input.bit),
        }
    };
    if !commands.is_empty() {
        data["commands"] = commands.into();
    }
    if !downloads.is_empty() {
        data["downloads"] = downloads.into();
    }
    if !no_ops.is_empty() {
        data["no_ops"] = no_ops.into();
    }
    if !voice.is_empty() {
        data["voice"] = voice.into();
    }
    let remaining = payload.len() * 8 - d.input.bit;
    message_end(&mut data, &mut d.offsets, "SVC_EOF", 4, eof, remaining);
    let decoded = d.input.decoded.data;
    d.offsets.apply(packet);
    packet.content.body.truncate(4);
    packet.content.body.extend(decoded);
    packet.metadata.decompressed = true;
    let name = Opcode::get_opcode_name(main).unwrap_or("SERVER_MESSAGE");
    packet.set_opcode(main.into());
    packet.set_packet_name(name.into());
    Ok((result, data))
}

fn command(d: &mut Decoder, session: &mut Session, result: &mut MessageState) -> Result<Value> {
    let number = d.number("sequence", 32)?;
    let start = d.input.decoded.bit;
    let text = d.string("text", 1024)?;
    let (cmd, args) = text.split_once(' ').unwrap_or((&text, ""));
    d.substring("command", start, 0..cmd.len());
    let mut row = json!({"sequence": number, "command": cmd, "text": text});
    if number <= session.server_command_seq {
        row["repeated"] = true.into();
        return Ok(row);
    }
    session.server_command_seq = number;
    session.server_command = Arc::from(text.as_str());
    match cmd {
        "cs" | "bcs0" | "bcs1" | "bcs2" => {
            let (slot, raw) = args
                .split_once(' ')
                .ok_or_else(|| anyhow::anyhow!("Missing configstring"))?;
            let index = slot.parse::<u16>()?;
            let index_start = text.len() - args.len();
            let value_start = text.len() - raw.trim_start().trim_start_matches('"').len();
            let text = raw.trim().trim_matches('"');
            // Long configstrings are split across a start, continuations and an end.
            let value = match cmd {
                "bcs0" => {
                    session.long_config = Some((index, text.into()));
                    return Ok(row);
                }
                "bcs1" | "bcs2" => {
                    let (slot, mut value) = session
                        .long_config
                        .take()
                        .ok_or_else(|| anyhow::anyhow!("Missing configstring start"))?;
                    ensure!(
                        slot == index && value.len() + text.len() < 8192,
                        "Invalid configstring continuation"
                    );
                    value.push_str(text);
                    if cmd == "bcs1" {
                        session.long_config = Some((index, value));
                        return Ok(row);
                    }
                    value
                }
                _ => text.into(),
            };
            if let Some(game) = &mut session.game {
                if (world::PLAYERS..world::PLAYERS + world::MAX_CLIENTS).contains(&index) {
                    // A nonempty replacement may be a rename, team or score change.
                    let old = game.config(index);
                    if old.is_empty() != value.is_empty() {
                        row["player_change"] = if value.is_empty() {
                            row["previous_name"] = game.player_name(index - world::PLAYERS).into();
                            "PLAYER_LEFT"
                        } else {
                            "PLAYER_JOINED"
                        }
                        .into();
                    }
                }
                Arc::make_mut(game).update(index, &value)?;
            }
            row["config"] = world::config_json(index, &value);
            d.substring("config/index", start, index_start..index_start + slot.len());
            if cmd == "cs" {
                let end = value_start + value.len();
                d.substring("config", start, index_start..end);
                d.substring("config/value", start, value_start..end);
                d.scope("config", |d| {
                    d.config_fields(&row["config"], &value, start + value_start * 8)
                });
            }
        }
        "chat" | "tchat" => {
            let begin = text.len() - args.trim_start_matches('"').len();
            let message = args.trim_matches('"');
            d.substring("message", start, begin..begin + message.len());
            row["message"] = world::plain(message).into();
        }
        "disconnect" => result.disconnect = Some(args.trim_matches('"').to_owned()),
        "map_restart" => session.reset_map(),
        _ => {}
    }
    Ok(row)
}

fn download(d: &mut Decoder) -> Result<Value> {
    // Inspect advertised blocks only. The observer never installs server files.
    let block = d.number("block", 16)?;
    let mut row = json!({"block": block});
    if block == 0 {
        let size = d.number("file_size_bytes", 32)? as i32;
        // A negative size announces an error string instead of block data.
        row["file_size_bytes"] = size.into();
        if size < 0 {
            row["error"] = d.string("error", 1024)?.into();
            return Ok(row);
        }
    }
    let len = d.number("size_bytes", 16)?;
    row["size_bytes"] = len.into();
    row["data"] = d.bytes("data", len as usize)?.into();
    Ok(row)
}

fn voip(d: &mut Decoder, op: u8, start: usize) -> Result<Value> {
    let codec = d.field_from("codec", start, |_| {
        Ok(if op == Opcode::SVC_VOIP_SPEEX {
            "SPEEX"
        } else {
            "OPUS"
        })
    })?;
    let sender = d.number("client_id", 16)?;
    let generation = d.number("generation", 8)?;
    let sequence = d.number("sequence", 32)?;
    let frames = d.number("frames", 8)?;
    let size = d.number("size_bytes", 16)?;
    let flags = d.number("flags", 2)?;
    let data = d.bytes("data", size as usize)?;
    Ok(json!({
        "codec": codec,
        "client_id": sender,
        "generation": generation,
        "sequence": sequence,
        "frames": frames,
        "size_bytes": size,
        "flags": super::labels::mask(flags, &["SPATIAL", "DIRECT"]),
        "data": data,
    }))
}
