use std::collections::VecDeque;
use std::sync::Arc;

use anyhow::{Result, ensure};
use serde_json::json;

use crate::client::prelude::*;

use super::config::Config;
use super::decode::{MAX_STRING_CHARS, Offsets, message_end};
use super::follow::Follow;
use super::huffman::Writer;
use super::network::{FRAGMENT_SIZE, apply_mask, checksum};
use super::opcodes::ClientOpcode as Opcode;
use super::triggers::Triggers;
use super::world::{GameState, Snapshot};

#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Challenge,
    Connecting,
    Connected,
    Replay,
}

#[derive(Clone)]
pub struct Session {
    pub config: Arc<Config>,
    pub phase: Phase,
    pub nonce: u32,
    pub qport: u16,
    pub challenge: u32,
    pub incoming: u32,
    outgoing: u32,
    pub server_command_seq: u32,
    pub server_command: Arc<str>,
    pub client_ack: u32,
    commands: VecDeque<(u32, Arc<str>)>,
    pub game: Option<Arc<GameState>>,
    pub snapshots: VecDeque<Arc<Snapshot>>,
    pub triggers: Triggers,
    follow: Follow,
    pub server_time: u32,
    pub long_config: Option<(u16, String)>,
}

impl Session {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            phase: Phase::Challenge,
            nonce: rand::random(),
            // qport is the client's per-session NAT identifier, not its UDP port.
            qport: rand::random(),
            challenge: 0,
            incoming: 0,
            outgoing: 0,
            server_command_seq: 0,
            server_command: "".into(),
            client_ack: 0,
            commands: VecDeque::new(),
            game: None,
            snapshots: VecDeque::new(),
            triggers: Triggers::default(),
            follow: Follow::default(),
            server_time: 0,
            long_config: None,
        }
    }

    pub fn get(ctx: &CtxMap) -> Result<&Self> {
        ctx.get::<Self>()
            .ok_or_else(|| anyhow::anyhow!("Missing OpenArena session"))
    }

    pub fn connected(&self) -> bool {
        self.phase == Phase::Connected
    }

    pub fn update(self) -> Request {
        Request::SetContext(Some(Box::new(move |ctx| {
            ctx.insert(self);
        })))
    }

    pub fn reject(self, text: String) -> Vec<HandlerOutput> {
        // Even a rejected gamestate carries the server ID needed to disconnect.
        vec![
            HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Error,
                text,
            }]),
            HandlerOutput::Requests(vec![self.update(), Request::Drop(super::PLUGIN_LABEL)]),
        ]
    }

    pub fn outputs(self, reply: Packet, ready: bool) -> Vec<HandlerOutput> {
        let mut requests = vec![self.update()];
        if ready {
            requests.push(Request::Ready);
        }
        vec![
            HandlerOutput::Requests(requests),
            HandlerOutput::Packets(vec![reply]),
        ]
    }

    pub fn reset_map(&mut self) {
        self.snapshots.clear();
        self.triggers = Triggers::default();
        self.follow = Follow::default();
    }

    pub fn update_camera(&mut self) -> Result<()> {
        // A reliable command already in flight will be resent by reply().
        if !self.config.spectator.follow
            || self
                .commands
                .back()
                .is_some_and(|(seq, _)| *seq > self.client_ack)
        {
            return Ok(());
        }
        if let (Some(game), Some(frame)) = (&self.game, self.snapshots.back())
            && frame.sequence == self.incoming
            && let Some(command) = self.follow.command(
                &self.config.spectator,
                game,
                &frame.player,
                self.server_time,
            )
        {
            self.queue(command)?;
        }
        Ok(())
    }

    pub fn queue(&mut self, command: String) -> Result<()> {
        // Quake III keeps the last 64 reliable commands for acknowledgements.
        ensure!(
            command.len() < MAX_STRING_CHARS,
            "OpenArena command exceeds MAX_STRING_CHARS"
        );
        let seq = self.commands.back().map_or(1, |(seq, _)| seq + 1);
        ensure!(
            seq - self.client_ack <= 64,
            "OpenArena reliable command queue overflow"
        );
        if self.commands.len() == 64 {
            self.commands.pop_front();
        }
        self.commands.push_back((seq, command.into()));
        Ok(())
    }

    pub fn acknowledged(&self, ack: u32) -> Result<&str> {
        if ack == 0 {
            return Ok("");
        }
        self.commands
            .iter()
            .find(|(seq, _)| *seq == ack)
            .map(|(_, cmd)| cmd.as_ref())
            .ok_or_else(|| anyhow::anyhow!("Invalid OpenArena command acknowledgement {ack}"))
    }

    pub fn reply(&mut self, closing: bool) -> Result<Packet> {
        self.outgoing += 1;
        let seq = self.outgoing;
        let mut body = seq.to_le_bytes().to_vec();
        body.extend(self.qport.to_le_bytes());
        let mut json = json!({"sequence": seq, "qport": self.qport});
        let mut packet = Packet::default();
        packet.set_type(PacketType::Outgoing);
        let mut offsets = Offsets::default();
        offsets
            .bytes
            .insert("sequence".into(), MetadataValue { offset: 0, size: 4 });
        offsets
            .bytes
            .insert("qport".into(), MetadataValue { offset: 4, size: 2 });
        if !self.config.game.legacy {
            let check = checksum(self.challenge, seq);
            body.extend(check.to_le_bytes());
            offsets
                .bytes
                .insert("checksum".into(), MetadataValue { offset: 6, size: 4 });
            json["checksum"] = check.into();
        }
        let mut writer = Writer::default();
        let server_id = self.game.as_ref().map_or(0, |game| game.server_id);
        for (key, value) in [
            ("server_id", server_id),
            ("message_ack", self.incoming),
            ("command_ack", self.server_command_seq),
        ] {
            let start = writer.decoded.bit;
            writer.bits(value, 32);
            json[key] = value.into();
            offsets.field(key.into(), body.len(), start, writer.decoded.bit);
        }

        let mut commands = Vec::new();
        for (seq, cmd) in &self.commands {
            if *seq <= self.client_ack {
                continue;
            }
            let key = format!("commands/{}", commands.len());
            let start = writer.decoded.bit;
            writer.bits(Opcode::CLC_CLIENT_COMMAND.into(), 8);
            let number = writer.decoded.bit;
            writer.bits(*seq, 32);
            offsets.field(
                format!("{key}/sequence"),
                body.len(),
                number,
                writer.decoded.bit,
            );
            let text = writer.decoded.bit;
            for byte in cmd.bytes().chain([0]) {
                writer.bits(byte.into(), 8);
            }
            offsets.field(format!("{key}/text"), body.len(), text, writer.decoded.bit);
            offsets.field(key, body.len(), start, writer.decoded.bit);
            commands.push(json!({"sequence": seq, "text": cmd.as_ref()}));
        }
        let mut opcode = Opcode::CLC_EOF;
        if !commands.is_empty() {
            json["commands"] = commands.into();
            opcode = Opcode::CLC_CLIENT_COMMAND;
        }

        if self.game.is_some() && !closing {
            let delta = self
                .snapshots
                .back()
                .is_some_and(|s| s.sequence == self.incoming);
            let movement = if delta {
                Opcode::CLC_MOVE
            } else {
                Opcode::CLC_MOVE_NO_DELTA
            };
            if opcode == Opcode::CLC_EOF {
                opcode = movement;
            }
            // An idle usercmd admits the spectator and acknowledges snapshots.
            // Zero changes means no buttons, angles, movement or weapon selection.
            let start = writer.decoded.bit;
            writer.bits(movement.into(), 8);
            offsets.field(
                "usercmd/delta".into(),
                body.len(),
                start,
                writer.decoded.bit,
            );
            let count = writer.decoded.bit;
            writer.bits(1, 8);
            offsets.field(
                "usercmd/count".into(),
                body.len(),
                count,
                writer.decoded.bit,
            );
            // The time selector is clear for an absolute 32-bit server time.
            let selector = writer.decoded.bit;
            writer.bits(0, 1);
            let time = writer.decoded.bit;
            offsets.field("usercmd/time_is_delta".into(), body.len(), selector, time);
            writer.bits(self.server_time, 32);
            offsets.field(
                "usercmd/server_time_ms".into(),
                body.len(),
                time,
                writer.decoded.bit,
            );
            writer.bits(0, 1);
            offsets.field("usercmd".into(), body.len(), start, writer.decoded.bit);
            offsets.field(
                "usercmd/input_changed".into(),
                body.len(),
                writer.decoded.bit - 1,
                writer.decoded.bit,
            );
            json["usercmd"] = json!({
                "delta": delta,
                "count": 1,
                "time_is_delta": false,
                "server_time_ms": self.server_time,
                "input_changed": false,
            });
        }
        let start = writer.decoded.bit;
        writer.bits(Opcode::CLC_EOF.into(), 8);
        let eof = start..writer.decoded.bit;
        let encoded_bits = writer.encoded.bit;
        let (mut payload, decoded) = writer.finish();
        message_end(
            &mut json,
            &mut offsets,
            "CLC_EOF",
            body.len(),
            eof,
            payload.len() * 8 - encoded_bits,
        );
        if self.config.game.legacy {
            apply_mask(
                &mut payload,
                12,
                self.challenge ^ server_id ^ self.incoming,
                &self.server_command,
            );
        }
        ensure!(
            payload.len() < FRAGMENT_SIZE,
            "OpenArena spectator command exceeds one datagram"
        );
        offsets.apply(&mut packet);
        let mut wire = body.clone();
        wire.extend(payload);
        body.extend(decoded);
        packet.set_encoded_body(wire);
        packet.set_opcode(opcode.into());
        packet.set_packet_name(
            Opcode::get_opcode_name(opcode)
                .unwrap_or("CLIENT_MESSAGE")
                .into(),
        );
        packet.set_body(body);
        packet.set_json(serialize_packet_json(&json)?);
        Ok(packet)
    }
}
