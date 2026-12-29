mod character;
mod disconnect;
mod game_pause;
mod hello;
mod join;
mod kick;
mod lock;
mod mods;
mod pause;
mod ready;
mod rules;
mod start;
mod types;

pub(super) use join::JOIN_BODY;
pub(super) use types::Slot;

#[cfg(test)]
mod tests;

use async_trait::async_trait;
use std::collections::{BTreeMap, hash_map::RandomState};
use std::hash::BuildHasher;
use std::time::{Duration, Instant};

use super::delivery;
use super::frame;
use super::heartbeat::keep_alive;
use super::network::PacketSerializer;
use super::opcodes::Opcode;
use crate::client::SharedContext;
use crate::client::prelude::*;

// The standard v5.0.2 build has four slots. Slot 0 belongs to the host.
pub(super) const LOBBY_SLOTS: usize = 4;

// Local observer policy. The host does not negotiate retransmission intervals.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(1);
const RETRY_INTERVAL: Duration = Duration::from_millis(100);
const MAX_RETRIES: u8 = 6;
// Give the local send queue time to flush the last GOTP before closing UDP.
const CLOSE_DELAY: Duration = Duration::from_millis(300);

#[async_trait]
impl OutputBuilder for super::BaronyPlugin {
    async fn build(&mut self, context: SharedContext) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = self.config()?;
        let packet = join::request(config)?;
        context.write().await.insert(Session::new(Instant::now()));

        Ok(vec![
            HandlerOutput::Packets(vec![packet]),
            HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Info,
                text: format!("Joining Barony as \"{}\" (observer)", config.character.name),
            }]),
        ])
    }
}

pub(super) struct LobbyProcessor;

impl Processor for LobbyProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        Ok(match tag {
            Opcode::HELO => vec![Box::new(hello::Handler)],
            Opcode::JOIN => vec![Box::new(join::Handler)],
            Opcode::STRT | Opcode::RSTR => vec![Box::new(start::Handler)],
            Opcode::KICK => vec![Box::new(kick::Handler)],
            Opcode::DISC => vec![Box::new(disconnect::Handler)],
            Opcode::REDY => vec![Box::new(ready::Handler)],
            Opcode::LOCK => vec![Box::new(lock::Handler)],
            Opcode::PLYR => vec![Box::new(character::Handler)],
            Opcode::SVFL => vec![Box::new(rules::Handler)],
            Opcode::MODS => vec![Box::new(mods::Handler)],
            Opcode::PAUS | Opcode::UNPS => vec![Box::new(pause::Handler)],
            Opcode::GPPU => vec![Box::new(game_pause::Handler)],
            _ => vec![],
        })
    }

    fn inspect_outgoing(&self, packet: &mut Packet, _: &CtxMap) -> anyhow::Result<()> {
        let Some(tag) = frame::tag(&packet.metadata.opcode) else {
            return Ok(());
        };
        match tag {
            Opcode::JOIN => join::inspect(packet),
            Opcode::DISC => disconnect::inspect(packet),
            Opcode::REDY => ready::inspect(packet),
            Opcode::PLYR => character::inspect(packet),
            Opcode::PAUS | Opcode::UNPS => pause::inspect(packet),
            _ => Ok(()),
        }
    }
}

struct Pending {
    packet: Packet,
    sent_at: Instant,
    retries: u8,
}

pub(super) struct Session {
    pub(super) player: Option<u8>,
    next_keepalive: Instant,
    next_sequence: u32,
    pending: BTreeMap<u32, Pending>,
    close_at: Option<(Instant, String)>,
}

impl Session {
    fn new(now: Instant) -> Self {
        Self {
            player: None,
            next_keepalive: now,
            // Barony v5.0.2 handleSafePacket() keeps recent sequences per
            // player slot across disconnects. Reusing zero on a fresh socket
            // can silently discard REDY before it reaches the lobby handler.
            next_sequence: RandomState::new().hash_one(now) as u32,
            pending: BTreeMap::new(),
            close_at: None,
        }
    }

    pub(super) fn player(&self) -> Option<u8> {
        self.player.filter(|_| self.close_at.is_none())
    }

    pub(super) fn confirm(&mut self, sequence: u32) {
        self.pending.remove(&sequence);
    }

    pub(super) fn safe(&mut self, payload: Packet, now: Instant) -> anyhow::Result<Packet> {
        let player = self
            .player()
            .ok_or_else(|| anyhow::anyhow!("Barony player slot not assigned"))?;
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        let packet = delivery::wrap(payload, player, sequence)?;
        self.pending.insert(
            sequence,
            Pending {
                packet: packet.clone(),
                sent_at: now,
                retries: 0,
            },
        );
        Ok(packet)
    }

    fn close(&mut self, reason: String) {
        self.close_at
            .get_or_insert_with(|| (Instant::now() + CLOSE_DELAY, reason));
    }

    pub(crate) fn tick(&mut self, now: Instant) -> anyhow::Result<Vec<HandlerOutput>> {
        if let Some((deadline, reason)) = &self.close_at {
            if now >= *deadline {
                anyhow::bail!("{reason}");
            }
            return Ok(vec![]);
        }
        let Some(player) = self.player else {
            return Ok(vec![]);
        };

        let mut packets = vec![];
        let mut expired = vec![];
        for (sequence, pending) in &mut self.pending {
            if now.saturating_duration_since(pending.sent_at) < RETRY_INTERVAL {
                continue;
            }
            if pending.retries >= MAX_RETRIES {
                expired.push(*sequence);
                continue;
            }
            pending.retries += 1;
            pending.sent_at = now;
            packets.push(pending.packet.clone());
        }
        let mut messages = vec![];
        for sequence in expired {
            if let Some(pending) = self.pending.remove(&sequence) {
                messages.push(Message {
                    msg_type: MsgType::Error,
                    text: format!(
                        "Barony {} sequence {sequence}: acknowledgement timed out",
                        pending.packet.metadata.packet_name
                    ),
                });
            }
        }
        if now >= self.next_keepalive {
            packets.push(self.safe(keep_alive(player)?, now)?);
            self.next_keepalive = now + KEEPALIVE_INTERVAL;
        }
        let mut outputs = vec![];
        if !packets.is_empty() {
            outputs.push(HandlerOutput::Packets(packets));
        }
        if !messages.is_empty() {
            outputs.push(HandlerOutput::Messages(messages));
        }
        Ok(outputs)
    }

    pub(super) fn disconnect_datagram(&self) -> Option<Vec<u8>> {
        let player = self.player()?;
        // Closing the socket leaves no opportunity to retransmit DISC.
        let packet = delivery::wrap(
            disconnect::request(player).ok()?,
            player,
            self.next_sequence,
        )
        .ok()?;
        PacketSerializer.serialize(&packet, &CtxMap::new()).ok()
    }
}
