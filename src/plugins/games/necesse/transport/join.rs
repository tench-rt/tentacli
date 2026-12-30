use super::super::{
    config::Connection,
    events::RADIUS,
    level::types::{TILES, island, region_at},
    opcodes::Opcode as Op,
};
use super::{datagram::frame, requests};
use crate::client::prelude::*;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

// PacketRequestPacket.RequestType ordinals, not packet IDs.
const WORLD: u8 = 0;
const STATS: u8 = 1;
const LEVEL: u8 = 2;

// PacketDisconnect.Code.SERVER_STOPPED allows a fresh connection after
// a restart. Credential, character and version failures are terminal.
pub(super) const SERVER_STOPPED: u32 = 4;

#[derive(Default)]
struct View {
    expected: Option<String>,
    level: Option<String>,
    size: [i32; 2],
    player_level: Option<String>,
    center: Option<(i32, i32)>,
    requested: BTreeSet<(i32, i32)>,
    received: BTreeSet<(i32, i32)>,
    hash: i32,
    spawn: Option<Vec<u8>>,
    spawned: bool,
}

impl View {
    fn requests(&mut self, out: &mut Vec<Vec<u8>>, retry: bool) {
        let Some((x, y)) = self.center else {
            return;
        };
        if self.level.is_none() || self.level != self.player_level {
            return;
        }
        // Local observer window: two regions beyond the current one. A zero
        // map dimension denotes the unbounded 1.4 surface, including negatives.
        let inside = |r: i32, n: i32| n == 0 || (r >= 0 && r <= (n - 1) / TILES);
        let mut next = BTreeSet::new();
        for rx in x.saturating_sub(RADIUS)..=x.saturating_add(RADIUS) {
            for ry in y.saturating_sub(RADIUS)..=y.saturating_add(RADIUS) {
                if inside(rx, self.size[0]) && inside(ry, self.size[1]) {
                    next.insert((rx, ry));
                }
            }
        }
        for &at in self.requested.difference(&next) {
            out.push(requests::region(Op::UNLOAD_REGION, self.hash, at));
            self.received.remove(&at);
        }
        for &at in &next {
            if !self.requested.contains(&at) || (retry && !self.received.contains(&at)) {
                out.push(requests::region(Op::REQUEST_REGION_DATA, self.hash, at));
            }
        }
        let first = self.requested.is_empty();
        self.requested = next;
        if !self.spawned
            && (first || retry)
            && let Some(spawn) = &self.spawn
        {
            out.push(spawn.clone());
        }
    }

    fn received(&mut self, v: &Value) {
        if let (Some(x), Some(y)) = (v["region_x"].as_i64(), v["region_y"].as_i64()) {
            let pos = (x as i32, y as i32);
            if self.requested.contains(&pos) {
                self.received.insert(pos);
            }
        }
    }
}

pub(super) struct Join {
    config: Connection,
    hello: Vec<u8>,
    session: Option<[u8; 8]>,
    slot: Option<u8>,
    players: Vec<bool>,
    requested_players: BTreeSet<u8>,
    selection: Option<Vec<u8>>,
    ready: bool,
    view: View,
    out: Vec<Vec<u8>>,
    retry_at: Instant,
}

impl Join {
    pub fn new(cfg: &Connection) -> Result<Self> {
        let password = std::env::var("NECESSE_SERVER_PASSWORD").unwrap_or_default();
        let hello = requests::connect(cfg.identity()?, &password);
        Ok(Self {
            config: cfg.clone(),
            hello,
            session: None,
            slot: None,
            players: vec![],
            requested_players: BTreeSet::new(),
            selection: None,
            ready: false,
            view: View::default(),
            out: Vec::new(),
            retry_at: Instant::now(),
        })
    }

    pub fn slot(&self) -> Option<u8> {
        self.slot
    }

    pub fn drain(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.out)
    }

    // NetworkPacket has already been reassembled. Never publish the session
    // echo or a desktop identity to JSON, HEX or TEN. Keep all byte offsets.
    pub fn redact(&mut self, message: &mut [u8]) {
        let Some((id, body)) = message.split_first_chunk_mut::<2>() else {
            return;
        };
        use super::super::{decode::redact, item, mob, player, social};
        match u16::from_be_bytes(*id) {
            Op::CONNECT_APPROVED if body.len() >= 8 => {
                self.session = Some(body[..8].try_into().unwrap());
                body[..8].fill(0);
            }
            Op::PLAYER_GENERAL => redact(body, player::general::read),
            Op::PLAYER_SYNC => redact(body, |d| player::player_sync::read(d, self.slot)),
            Op::CLIENT_RELATIONSHIP_DATA => redact(body, social::client_relationship_data::read),
            Op::PLAYER_JOINED_TEAM | Op::PLAYER_LEFT_TEAM | Op::PLAYER_TEAM_REQUEST_RECEIVE
                if body.len() >= 8 =>
            {
                body[..8].fill(0);
            }
            Op::SPAWN_MOB => redact(body, mob::spawn_mob::read),
            Op::SPAWN_PICKUP_ENTITY => redact(body, item::spawn_pickup_entity::read),
            Op::PICKUP_ITEM_ENTITY_PICKUP => redact(body, item::pickup_item_entity_pickup::read),
            _ => {}
        }
    }

    pub fn retry(&mut self, now: Instant) {
        if now < self.retry_at {
            return;
        }
        self.retry_at = now + Duration::from_secs(2);
        self.requested_players.clear();
        let Some(slot) = self.slot else {
            self.out.push(self.hello.clone());
            return;
        };
        if let Some(request) = &self.selection {
            self.out.push(request.clone());
        }
        if self.view.level.is_none() {
            self.out.push(frame(Op::REQUEST_PACKET, &[LEVEL]));
        }
        if self.view.center.is_none() || self.view.player_level != self.view.level {
            self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[slot]));
        }
        self.view.requests(&mut self.out, true);
    }

    fn approved(&mut self, v: &Value) -> Result<()> {
        let slot = v["slot"]
            .as_u64()
            .context("Missing Necesse observer slot")? as u8;
        let slots = v["slots"].as_u64().context("Missing Necesse slot count")? as u8;
        ensure!(slot < slots && slots <= 250, "Invalid Necesse player slot");
        self.slot = Some(slot);
        self.players.resize(slots.into(), false);
        self.hello.clear();
        self.out.push(frame(Op::REQUEST_PACKET, &[WORLD]));
        self.out.push(frame(Op::REQUEST_PACKET, &[LEVEL]));
        if v["needs_appearance"] == true {
            self.selection = Some(requests::appearance(slot, &self.config));
        } else if let Some(character) = v["character_id"].as_i64() {
            self.selection = Some(requests::select(character as i32));
        }
        if let Some(msg) = &self.selection {
            self.out.push(msg.clone());
        }
        self.out.push(frame(Op::REQUEST_PACKET, &[STATS]));
        self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[slot]));
        // A missing remote slot is answered with Disconnect(MISSING_CLIENT).
        for other in 0..slots {
            if other != slot {
                self.requested_players.insert(other);
                self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[other]));
            }
        }
        Ok(())
    }

    pub fn receive(&mut self, op: u16, v: &Value) -> Result<Vec<HandlerOutput>> {
        let own = self.slot.is_some_and(|s| v["slot"] == s);
        let fail = match op {
            Op::REQUEST_PASSWORD => Some("Set NECESSE_SERVER_PASSWORD"),
            Op::MODS_MISMATCH => Some("Expected a vanilla Necesse 1.4.1 server"),
            Op::CHARACTER_SELECT_ERROR => Some("Server rejected the Necesse observer character"),
            Op::DISCONNECT if own || v["slot"] == 255 => {
                Some(v["reason"].as_str().unwrap_or("Disconnected"))
            }
            _ => None,
        };
        if let Some(text) = fail {
            let reason = if op == Op::DISCONNECT {
                v["code"].as_u64().unwrap_or_default() as u32
            } else {
                u32::from(op)
            };
            return Ok(vec![
                HandlerOutput::Messages(vec![Message {
                    msg_type: MsgType::Error,
                    text: format!("Necesse: {text}"),
                }]),
                HandlerOutput::Requests(vec![Request::Disconnect(reason)]),
            ]);
        }
        if op == Op::CONNECT_APPROVED && self.slot.is_none() {
            self.approved(v)?;
        }
        let Some(slot) = self.slot else {
            return Ok(vec![]);
        };
        // A returning character may spawn without an appearance broadcast.
        // Ask for its identity once per retry window, never on every move.
        if !own
            && let Some(other) = v["slot"].as_u64().and_then(|n| u8::try_from(n).ok())
            && let Some(known) = self.players.get_mut(usize::from(other))
        {
            match op {
                Op::PLAYER_GENERAL => {
                    *known = true;
                    self.requested_players.remove(&other);
                }
                Op::DISCONNECT | Op::PLAYER_LEVEL_CHANGE => {
                    *known = false;
                    self.requested_players.remove(&other);
                }
                Op::PLAYER_SYNC if v["same_level"] == false => *known = false,
                Op::SPAWN_PLAYER | Op::PLAYER_MOVEMENT | Op::PLAYER_SYNC
                    if !*known && self.requested_players.insert(other) =>
                {
                    self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[other]));
                }
                _ => {}
            }
        }
        match op {
            Op::PING => {
                let key = v["response_key"]
                    .as_i64()
                    .context("Missing Necesse ping key")? as i32;
                // -1 is already the response to a client-initiated probe.
                if key != -1 {
                    self.out.push(frame(Op::PING, &key.to_be_bytes()));
                }
            }
            Op::REQUEST_SESSION => {
                if let Some(cookie) = self.session {
                    self.out.push(frame(Op::UPDATE_SESSION, &cookie));
                }
            }
            Op::REQUEST_CLIENT_INSTALLED_DLC => {
                self.out
                    .push(frame(Op::CLIENT_INSTALLED_DLC, &[slot, 0, 0, 0, 0]));
            }
            Op::NEED_REQUEST_SELF => self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[slot])),
            Op::PLAYER_LEVEL_CHANGE | Op::PLAYER_PRIVATE_SYNC
                if (own || op == Op::PLAYER_PRIVATE_SYNC && self.view.level.is_some())
                    && self.view.level.as_deref() != v["level"]["name"].as_str() =>
            {
                self.view = View {
                    expected: v["level"]["name"].as_str().map(str::to_owned),
                    ..View::default()
                };
                self.players.fill(false);
                self.requested_players.clear();
                self.out.push(frame(Op::REQUEST_PACKET, &[LEVEL]));
                self.out.push(frame(Op::REQUEST_PLAYER_DATA, &[slot]));
            }
            Op::LEVEL_DATA => {
                let level = &v["level"];
                let name = level["name"].as_str().context("Missing Necesse level")?;
                if self
                    .view
                    .expected
                    .as_deref()
                    .is_some_and(|expected| expected != name)
                {
                    return Ok(vec![]);
                }
                self.view.level = Some(name.to_owned());
                self.view.hash = level["hash"]
                    .as_i64()
                    .context("Missing Necesse level hash")? as i32;
                self.view.size = [
                    v["width"].as_i64().unwrap_or(0) as i32,
                    v["height"].as_i64().unwrap_or(0) as i32,
                ];
                self.view.spawn = Some(requests::spawn(slot, name, island(level)));
                self.view.requests(&mut self.out, false);
            }
            Op::PLAYER_APPEARANCE if own => self.selection = None,
            Op::PLAYER_GENERAL if own => {
                self.view.player_level = v["level"]["name"].as_str().map(str::to_owned);
                self.view.center = region_at(&v["spawn"]["position"]);
                self.view.requests(&mut self.out, false);
            }
            Op::PLAYER_MOVEMENT if own && v["level_hash"] == self.view.hash => {
                let center = region_at(&v["position"]);
                if center.is_some() && self.view.center != center {
                    self.view.center = center;
                    self.view.requests(&mut self.out, false);
                }
            }
            Op::REGION_DATA if v["level_hash"] == self.view.hash => self.view.received(v),
            Op::REGIONS_DATA if v["level_hash"] == self.view.hash => {
                for region in v["regions"].as_array().into_iter().flatten() {
                    self.view.received(region);
                }
            }
            Op::SPAWN_PLAYER_RECEIPT if v["request"] == true => {
                self.view.spawned = false;
                self.view.requests(&mut self.out, true);
            }
            Op::SPAWN_PLAYER_RECEIPT if self.view.spawn.is_some() => {
                self.view.spawned = true;
                self.selection = None;
                if !self.ready {
                    self.ready = true;
                    return Ok(vec![
                        HandlerOutput::Requests(vec![Request::Ready]),
                        HandlerOutput::Messages(vec![Message {
                            msg_type: MsgType::Info,
                            text: format!(
                                "Necesse 1.4.1: observing {} in slot {}",
                                self.view.level.as_deref().unwrap_or_default(),
                                slot
                            ),
                        }]),
                    ]);
                }
            }
            _ => {}
        }
        Ok(Vec::new())
    }
}
