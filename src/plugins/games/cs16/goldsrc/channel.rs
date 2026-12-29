use std::time::{Duration, Instant};

use serde_json::json;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

use super::opcodes::Client;
use super::{idle::Idle, munge};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::cs16::config::Connection;

// In the first word bit 31 indicates reliable data and bit 30 a fragment
// header. In the second word bit 31 is the peer's alternating ACK bit.
pub const RELIABLE: u32 = 1 << 31;
pub const FRAGMENT: u32 = 1 << 30;
pub const SEQUENCE: u32 = FRAGMENT - 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Challenge,
    Connecting,
    Signon,
    Running,
}

#[derive(Clone, Debug)]
pub enum Command {
    String(String),
    NoResources,
    Consistency(super::resources::Consistency),
}

#[derive(Clone, Default)]
pub struct Response {
    pub commands: Vec<Command>,
    pub checks: Option<Vec<super::resources::Check>>,
    pub ready: bool,
    pub reconnect: bool,
    // Request::Disconnect protocol codes used by Cs16Plugin::recovery_action.
    pub disconnect: Option<u32>,
    pub join_error: Option<&'static str>,
}

impl Response {
    pub fn send(&mut self, text: impl Into<String>) {
        self.commands.push(Command::String(text.into()));
    }
}

pub struct Live {
    pub config: Connection,
    pub phase: Phase,
    pub channel: Channel,
    pub steam: Option<super::connection::SteamSession>,
}

impl Live {
    pub fn new(config: Connection) -> Self {
        Self {
            config,
            phase: Phase::Challenge,
            channel: Channel::default(),
            steam: None,
        }
    }

    pub fn connected(&self) -> bool {
        matches!(self.phase, Phase::Signon | Phase::Running)
    }

    pub fn farewell(&self) -> Option<Vec<u8>> {
        if !self.connected() {
            return None;
        }
        let mut channel = self.channel.clone();
        channel.pending.clear();
        channel.queue = vec![Command::String("dropclient\n".into())];
        channel.delta = None;
        channel.idle = None;
        Some(channel.reply().content.encoded_body?.into_vec())
    }
}

#[derive(Clone, Default)]
pub struct Channel {
    incoming: u32,
    incoming_bit: u32,
    outgoing: u32,
    outgoing_bit: u32,
    last_reliable: u32,
    resend: bool,
    pending: Vec<Command>,
    pub queue: Vec<Command>,
    pub delta: Option<u8>,
    idle: Option<Idle>,
    last_send: Option<Instant>,
}

impl Channel {
    pub fn start_player(&mut self, state: &super::state::State) -> anyhow::Result<()> {
        let fields = state
            .descriptions
            .get("usercmd_t")
            .ok_or_else(|| anyhow::anyhow!("Server did not send the usercmd_t table"))?;
        self.idle = Some(Idle::new(fields)?);
        Ok(())
    }

    pub fn stop_player(&mut self) {
        self.idle = None;
    }

    // ReHLDS HLTV NetChannel::ProcessIncoming. A matching bit from a packet
    // sent before our outstanding command cannot acknowledge that command.
    pub fn receive(&mut self, sequence: u32, ack: u32) {
        self.incoming = sequence & SEQUENCE;
        self.incoming_bit ^= sequence & RELIABLE;
        let number = ack & !RELIABLE;
        if !self.pending.is_empty() && number >= self.last_reliable && number <= self.outgoing {
            if ack & RELIABLE == self.outgoing_bit {
                self.pending.clear();
                self.resend = false;
            } else if number > self.last_reliable {
                self.resend = true;
            }
        }
    }

    pub fn reply(&mut self) -> Packet {
        let fresh = self.pending.is_empty() && !self.queue.is_empty();
        if fresh {
            self.pending = std::mem::take(&mut self.queue);
            self.outgoing_bit ^= RELIABLE;
        }
        let reliable = fresh || self.resend;
        self.resend = false;
        self.outgoing += 1;
        let now = Instant::now();
        self.last_send = Some(now);
        let seq = self.outgoing | if reliable { RELIABLE } else { 0 };
        let ack = self.incoming | self.incoming_bit;
        let mut wire = [seq.to_le_bytes(), ack.to_le_bytes()].concat();
        let mut body = wire.clone();
        let mut data = json!({
            "sequence": self.outgoing,
            "ack": self.incoming,
            "reliable": reliable,
            "ack_reliable": self.incoming_bit != 0,
            "commands": [],
        });
        let mut packet = Packet::default();
        for (key, offset) in [("sequence", 0), ("ack", 4)] {
            packet
                .metadata
                .offsets_info
                .insert(key.into(), MetadataValue { offset, size: 4 });
        }
        let mut main = Client::CLC_NOP;
        if reliable {
            self.last_reliable = self.outgoing;
            for (index, cmd) in self.pending.iter().enumerate() {
                let (code, value, bytes) = match cmd {
                    Command::String(text) => (
                        Client::CLC_STRINGCMD,
                        json!(text),
                        [text.as_bytes(), &[0]].concat(),
                    ),
                    // Tentacli advertises zero custom files.
                    Command::NoResources => (Client::CLC_RESOURCELIST, json!(0), vec![0, 0]),
                    Command::Consistency(checks) => {
                        let length = checks.data.len() as u16;
                        let mut bytes = length.to_le_bytes().to_vec();
                        bytes.extend_from_slice(&checks.data);
                        (
                            Client::CLC_FILECONSISTENCY,
                            json!({"files_checked":checks.count,"size":length}),
                            bytes,
                        )
                    }
                };
                if main == Client::CLC_NOP {
                    main = code;
                }
                wire.push(code);
                wire.extend_from_slice(&bytes);
                if let Command::Consistency(checks) = cmd {
                    let start = wire.len() - checks.data.len();
                    munge::command(&mut wire[start..], checks.generation);
                }
                data["commands"].as_array_mut().unwrap().push(value);
                packet.metadata.offsets_info.insert(
                    format!("commands/{index}"),
                    MetadataValue {
                        offset: body.len(),
                        size: bytes.len(),
                    },
                );
                body.extend(bytes);
            }
        }
        if let Some(frame) = self
            .idle
            .as_mut()
            .and_then(|idle| idle.next(now, self.outgoing))
        {
            if !reliable {
                main = Client::CLC_MOVE;
            }
            wire.push(Client::CLC_MOVE);
            let start = wire.len();
            wire.extend_from_slice(&frame.bytes);
            munge::command(&mut wire[start + 2..], self.outgoing);
            data["frame"] = json!({"msec":frame.msec, "input":"No buttons or movement"});
            let bit = body.len() * 8 + frame.time_bit;
            packet.metadata.offsets_info.insert(
                "frame/msec".into(),
                MetadataValue {
                    offset: bit / 8,
                    size: 2,
                },
            );
            packet
                .metadata
                .bit_ranges
                .insert("frame/msec".into(), bit..bit + 8);
            body.extend(frame.bytes);
        }
        if let Some(base) = self.delta {
            if main == Client::CLC_NOP {
                main = Client::CLC_DELTA;
            }
            wire.extend([Client::CLC_DELTA, base]);
            data["delta_from"] = json!(base);
            packet.metadata.offsets_info.insert(
                "delta_from".into(),
                MetadataValue {
                    offset: body.len(),
                    size: 1,
                },
            );
            body.push(base);
        }
        // NetChannel::TransmitOutgoing pads short datagrams with clc_nop.
        wire.resize(wire.len().max(16), Client::CLC_NOP);
        munge::encode(&mut wire[8..], seq as u8);
        packet.set_packet_name(Client::get_opcode_name(main).unwrap().into());
        packet.set_type(PacketType::Outgoing);
        packet.set_opcode(main.into());
        packet.set_body(body);
        packet.set_json(data.to_string());
        packet.set_encoded_body(wire);
        packet
    }
}

// Most ACKs go out immediately with a server update. Keep a paused game
// connected on the same socket. No player controls are pressed.
pub async fn keep_alive(
    context: SharedContext,
    packets: Sender<Vec<Packet>>,
    cancel: CancellationToken,
) {
    let interval = Duration::from_secs(1);
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return,
            _ = tokio::time::sleep(interval) => {}
        }
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return;
        };
        if live.connected()
            && live
                .channel
                .last_send
                .is_some_and(|t| t.elapsed() >= interval)
            && let Ok(permit) = packets.try_reserve()
        {
            permit.send(vec![live.channel.reply()]);
        }
    }
}
