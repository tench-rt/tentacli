use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};

use super::goldsrc::state::State;
use super::objectives::Hostage;
use crate::client::prelude::*;

// GoldSrc uses 11-bit edict numbers. Team and objective keys live above
// that range, so slot one, team one and hostage one never alias.
pub const BOMB: u16 = 0x2000;
pub const HOSTAGES: u16 = 0x2100;
const TEAMS: u16 = 0x1000;

pub fn team_key(team: &str) -> Option<u16> {
    match team {
        "TERRORIST" => Some(TEAMS + 1),
        "CT" => Some(TEAMS + 2),
        "SPECTATOR" => Some(TEAMS + 3),
        _ => None,
    }
}

pub fn team_name(index: i16) -> Option<&'static str> {
    match index {
        1 => Some("TERRORIST"),
        2 => Some("CT"),
        3 => Some("SPECTATOR"),
        _ => None,
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Stats {
    pub team: Option<String>,
    pub frags: Option<i16>,
    pub deaths: Option<i16>,
    pub health: Option<i32>,
    pub dead: Option<bool>,
    pub money: Option<i32>,
    pub flags: Option<u8>,
    pub location: Option<String>,
    pub fov: Option<u8>,
    pub radar: Option<[f32; 3]>,
    // HLDS queues reliable scoreboard changes before the spectator
    // round marker. The receiver uses these sequence numbers locally.
    #[serde(skip)]
    pub score_sequence: u32,
    #[serde(skip)]
    pub flags_sequence: u32,
    #[serde(skip)]
    pub money_sequence: u32,
    #[serde(skip)]
    pub health_sequence: u32,
}

impl Stats {
    pub fn team_id(&self, state: &State) -> Option<u64> {
        self.team
            .as_deref()
            .and_then(team_key)
            .map(|key| state.id(key))
    }

    // Both ScoreAttrib and individual HLTV health updates can be the
    // first evidence of a respawn. Other HP changes only affect the player.
    pub fn set_dead(&mut self, state: &State, dead: bool, row: &mut Value) {
        if self.dead.replace(dead) != Some(dead)
            && let Some(id) = self.team_id(state)
        {
            row["team_object_id"] = json!(id);
            row["team_kind"] = json!("Team");
        }
    }

    // Both TeamInfo and ScoreInfo can move a player. Keep both sides on
    // the packet so a pinned team's roster change leads to its source.
    pub fn set_team(&mut self, state: &State, team: Option<String>, row: &mut Value) {
        if self.team != team
            && let Some(previous) = self.team_id(state)
        {
            row["previous_team_object_id"] = json!(previous);
            row["previous_team_kind"] = json!("Team");
        }
        self.team = team;
        if let Some(id) = self.team_id(state) {
            row["team_object_id"] = json!(id);
            row["team_kind"] = json!("Team");
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Bomb {
    pub status: &'static str,
    pub carrier: Option<u16>,
    pub position: Option<[f32; 3]>,
}

#[derive(Clone, Default)]
pub struct Game {
    pub joining: super::teams::Join,
    pub weapons: Arc<BTreeMap<u8, String>>,
    pub stats: BTreeMap<u16, Stats>,
    pub scores: BTreeMap<String, (i16, u32)>,
    pub bomb: Option<Bomb>,
    pub hostages: BTreeMap<u8, Hostage>,
    pub round: u32,
    pub restart_pending: bool,
    pub waiting_for_target: bool,
    pub seconds: Option<(i16, u32)>,
    pub result: Option<String>,
}

impl Game {
    pub fn clear_slot(&mut self, slot: u16) {
        self.stats.remove(&slot);
        if self.bomb.as_ref().is_some_and(|b| b.carrier == Some(slot)) {
            self.bomb = None;
        }
    }

    pub fn new_round(&mut self, state: &mut State) {
        // A restart announcement includes a countdown. Keep the current
        // scoreboard until RestartRound actually resets the HLTV view.
        if std::mem::take(&mut self.restart_pending) {
            self.round = 0;
            self.scores.retain(|_, (_, seq)| *seq == state.sequence);
            for player in self.stats.values_mut() {
                if player.score_sequence != state.sequence {
                    player.frags = None;
                    player.deaths = None;
                }
                if player.money_sequence != state.sequence {
                    player.money = None;
                }
            }
        }
        self.round += 1;
        // On de_dust2, ScoreAttrib(1,2) and BombPickup precede the two
        // HLTV reset markers in the same datagram. Keep the new carrier.
        let fresh_carrier = self
            .bomb
            .as_ref()
            .and_then(|b| b.carrier)
            .and_then(|id| self.stats.get(&id))
            .is_some_and(|p| p.flags_sequence == state.sequence);
        if self.bomb.is_some() && !fresh_carrier {
            state.retire(BOMB);
            self.bomb = None;
        }
        self.hostages.retain(|&number, hostage| {
            if hostage.begin_round(state) {
                true
            } else {
                state.retire(HOSTAGES + u16::from(number));
                false
            }
        });
        self.result = None;
        self.seconds = self.seconds.filter(|(_, seq)| *seq == state.sequence);
        for player in self.stats.values_mut() {
            if player.flags_sequence != state.sequence {
                player.flags = None;
                player.dead = None;
            }
            if player.health_sequence != state.sequence {
                player.health = None;
            }
            player.location = None;
            player.radar = None;
            player.fov = None;
        }
    }

    pub fn bomb_status(
        &mut self,
        status: &'static str,
        carrier: Option<u16>,
        position: Option<[f32; 3]>,
    ) {
        self.bomb = Some(Bomb {
            status,
            carrier,
            position,
        });
    }
}

// Build the card only when it is inspected. Inventory, HUD and scoreboard
// updates need not duplicate the engine's full set of entity fields.
struct View<'a> {
    state: &'a State,
    game: &'a Game,
}

impl<'a> View<'a> {
    fn new(ctx: &'a CtxMap) -> Option<Self> {
        Some(Self {
            state: ctx.get()?,
            game: ctx.get()?,
        })
    }

    fn position(&self, slot: u16) -> Option<[f32; 3]> {
        if self.state.playing
            && slot == self.state.local_slot
            && let Some(xyz) = self.state.client_position()
        {
            return Some(xyz);
        }
        self.state
            .fields(slot)
            .and_then(State::position)
            .or_else(|| self.game.stats.get(&slot)?.radar)
    }

    fn teams(&self) -> BTreeSet<&str> {
        self.game
            .scores
            .keys()
            .map(String::as_str)
            .chain(self.game.stats.values().filter_map(|s| s.team.as_deref()))
            .filter(|t| team_key(t).is_some())
            .collect()
    }

    fn row(&self, key: u16) -> Option<ObjectRow> {
        let s = self.state;
        let (kind, name, position) = if key == BOMB {
            let bomb = self.game.bomb.as_ref()?;
            let position = bomb
                .carrier
                .and_then(|id| self.position(id))
                .or(bomb.position);
            let name = match bomb.carrier {
                Some(id) => format!("C4 · {} by {}", bomb.status, s.name(id)),
                None => format!("C4 · {}", bomb.status),
            };
            ("Objective", name, position)
        } else if key >= HOSTAGES {
            let id = u8::try_from(key - HOSTAGES).ok()?;
            (
                "Objective",
                format!("Hostage {id} · radar"),
                self.game.hostages.get(&id)?.position(s),
            )
        } else if key >= TEAMS {
            let team = self
                .teams()
                .into_iter()
                .find(|t| team_key(t) == Some(key))?;
            ("Team", team.into(), None)
        } else {
            let fields = s.fields(key);
            if s.vacant.contains(&key)
                || (fields.is_none()
                    && !s.players.contains_key(&key)
                    && !self.game.stats.contains_key(&key))
            {
                return None;
            }
            (s.kind(key), s.label(key, fields), self.position(key))
        };
        Some(ObjectRow {
            id: s.id(key),
            kind,
            name,
            position,
        })
    }

    fn list(&self) -> Vec<ObjectRow> {
        let mut keys = BTreeSet::new();
        keys.extend(self.state.players.keys().copied());
        keys.extend(self.game.stats.keys().copied());
        if let Some(frame) = self.state.frames.back() {
            keys.extend(frame.entities.keys().copied());
        }
        keys.extend(self.teams().into_iter().filter_map(team_key));
        if self.game.bomb.is_some() {
            keys.insert(BOMB);
        }
        keys.extend(
            self.game
                .hostages
                .keys()
                .map(|&id| HOSTAGES + u16::from(id)),
        );
        keys.into_iter().filter_map(|key| self.row(key)).collect()
    }

    fn team_card(&self, row: &ObjectRow) -> Value {
        let mut members = Vec::new();
        let mut players = Vec::new();
        for (&slot, stats) in &self.game.stats {
            if self.state.vacant.contains(&slot) || stats.team.as_deref() != Some(&row.name) {
                continue;
            }
            members.push(json!({
                "object_id": self.state.id(slot),
                "name": self.state.name(slot)
            }));
            // HLTV occupies a spectator slot and can receive TeamInfo too.
            if !self.state.players.get(&slot).is_some_and(|p| p.proxy) {
                players.push(stats);
            }
        }

        // Observer renders properties in insertion order. Put changing values
        // ahead of the roster, which can fill several screens on a busy server.
        // TeamScore counts rounds won. ScoreInfo describes individual players
        // and can arrive after TeamInfo, so never sum a partially known roster.
        let mut card = json!({});
        if row.name != "SPECTATOR" {
            card["score"] = json!(self.game.scores.get(&row.name).map(|score| score.0));
        }
        card["player_count"] = json!(players.len());
        if players.len() < members.len() {
            card["hltv_count"] = json!(members.len() - players.len());
        }
        if row.name != "SPECTATOR" && !players.is_empty() {
            let alive: Option<usize> = players
                .iter()
                .map(|p| p.dead.map(|d| usize::from(!d)))
                .sum();
            let frags: Option<i32> = players.iter().map(|p| p.frags.map(i32::from)).sum();
            let deaths: Option<i32> = players.iter().map(|p| p.deaths.map(i32::from)).sum();
            card["alive_count"] = json!(alive);
            card["frags"] = json!(frags);
            card["deaths"] = json!(deaths);
        }
        card["observed_round"] = json!(self.game.round);
        card["last_round_clock_seconds"] = json!(self.game.seconds.map(|clock| clock.0));
        card["result"] = json!(self.game.result);
        card["object_id"] = json!(row.id);
        card["object_type"] = json!(row.kind);
        card["name"] = json!(row.name);
        card["map"] = json!(self.state.level);
        card["members"] = Value::Array(members);
        card
    }

    fn inspect(&self, id: u64) -> Option<Value> {
        let key = id as u16;
        let row = self.row(key)?;
        if id != row.id {
            return None;
        }
        if row.kind == "Team" {
            return Some(self.team_card(&row));
        }
        // Pin::apply reads object_type on every sample. A previously unknown
        // model can acquire a type without creating a new object lifetime.
        let mut card = json!({"object_type":row.kind,"name":row.name});
        if let Some(xyz) = row.position {
            card["position"] = json!(xyz);
        }
        match key {
            0..TEAMS => {
                if self.state.playing && key == self.state.local_slot {
                    card["local_player"] = json!(true);
                }
                if let Some(fields) = self.state.fields(key) {
                    // The model seen in the snapshot may be overridden by
                    // a mod independently of the player's userinfo choice.
                    if let Some(model) = self.state.model(fields) {
                        card["model"] = json!(model);
                    }
                    if self.state.player(key) {
                        if let Some(weapon) = self.state.precached_model(fields, "weaponmodel") {
                            if self
                                .game
                                .stats
                                .get(&key)
                                .is_none_or(|stats| stats.dead != Some(true))
                                && let Some(name) = super::models::held_weapon(weapon)
                            {
                                card["holding"] = json!(name);
                            }
                            card["weapon_model"] = json!(weapon);
                        }
                    } else {
                        let owner = self
                            .state
                            .frames
                            .back()
                            .and_then(|frame| frame.owner_ids.get(&key))
                            .copied();
                        super::models::properties(self.state, fields, owner, &mut card);
                    }
                }
                if let Some(info) = self.state.players.get(&key) {
                    card["user_id"] = json!(info.user_id);
                    card["player_model"] = json!(info.model);
                    card["hltv"] = json!(info.proxy);
                }
                if let Some(stats) = self.game.stats.get(&key) {
                    card["scoreboard"] = json!(stats);
                    if let Some(team) = stats.team_id(self.state) {
                        card["team_object_id"] = json!(team);
                    }
                }
                if row.kind == "Hostage"
                    && let Some((&number, _)) = self
                        .game
                        .hostages
                        .iter()
                        .find(|(_, hostage)| hostage.linked_entity(self.state) == Some(id))
                {
                    card["hostage_number"] = json!(number);
                    card["hostage_object_id"] = json!(self.state.id(HOSTAGES + u16::from(number)));
                }
                card["entity_id"] = json!(key);
            }
            BOMB => {
                let bomb = self.game.bomb.as_ref()?;
                card["status"] = json!(bomb.status);
                if let Some(carrier) = bomb.carrier {
                    card["carrier_object_id"] = json!(self.state.id(carrier));
                    card["carrier"] = json!(self.state.name(carrier));
                }
            }
            _ => {
                let number = (key - HOSTAGES) as u8;
                card["hostage_number"] = json!(number);
                let hostage = self.game.hostages.get(&number)?;
                if let Some(id) = hostage.linked_entity(self.state) {
                    card["entity_object_id"] = json!(id);
                    card["entity_id"] = json!(id as u16);
                    card["position_source"] = json!("Model matched by radar position");
                } else if row.position.is_some() {
                    card["position_source"] = json!("HostagePos");
                }
            }
        }
        card["object_id"] = json!(id);
        card["map"] = json!(self.state.level);
        if key < TEAMS
            && let Some(fields) = self.state.fields(key)
        {
            card["fields"] = json!(fields);
        }
        Some(card)
    }
}

pub fn source() -> ObjectSource {
    ObjectSource {
        list: |ctx| View::new(ctx).map_or_else(Vec::new, |v| v.list()),
        inspect: |ctx, id| View::new(ctx)?.inspect(id),
        is_id: |field, id| id != 0 && (field == "object_id" || field.ends_with("_object_id")),
        type_label: |field, value| {
            (matches!(field, "kind" | "object_type") || field.ends_with("_kind")).then_some(value)
        },
    }
}
