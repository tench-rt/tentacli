use std::collections::VecDeque;
use std::sync::Arc;

use anyhow::{Result, ensure};

use crate::client::prelude::*;

use super::config::Config;
use super::decode::MAX_STRING_CHARS;
use super::follow::Follow;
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
        super::message::reply(self, self.outgoing, &self.commands, closing)
    }
}
