use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::world::{self, Fields, GameState, MAX_CLIENTS, Snapshot, position};

const ET_PUSH_TRIGGER: u64 = 8;
const ET_TELEPORT_TRIGGER: u64 = 9;

// Live observations belong to the sequence of accepted snapshots, not to
// their (possibly much older) delta bases. Entity slots are ten bits wide.
#[derive(Clone, Default)]
pub struct Triggers(Arc<BTreeMap<u16, Activation>>);

#[derive(Clone)]
struct Activation {
    kind: u64,
    model: u64,
    count: u64,
    time: u32,
    actor: Option<(u16, String)>,
    source: &'static str,
}

fn number(fields: &Fields, key: &str) -> u64 {
    fields.get(key).and_then(Value::as_u64).unwrap_or_default()
}

impl Activation {
    fn matches(&self, fields: &Fields) -> bool {
        self.kind == number(fields, "entity_type") && self.model == number(fields, "model_index")
    }
}

// SetMoverState starts a LINEAR_STOP leg at pos1 on activation and at
// pos2 on return. A lift or START_OPEN door can have a nonzero pos1.
fn mover_state(game: &GameState, id: u16, fields: &Fields) -> Option<&'static str> {
    let class = game.brush(fields)?.details.get("map_class")?.as_str()?;
    if !matches!(class, "func_button" | "func_door" | "func_plat") {
        return None;
    }
    let rest = game
        .baselines
        .get(&id)
        .filter(|base| base.get("model_index") == fields.get("model_index"))
        .map_or([0.; 3], |base| position(base));
    let at_start = position(fields) == rest;
    match fields
        .get("trajectory")
        .and_then(Value::as_str)
        .unwrap_or("STATIONARY")
    {
        "LINEAR_STOP" => Some(if at_start { "Activating" } else { "Returning" }),
        "STATIONARY" => Some(if at_start { "Ready" } else { "Active" }),
        _ => None,
    }
}

struct Frame<'a> {
    game: &'a GameState,
    current: &'a Snapshot,
    previous: Option<&'a Snapshot>,
}

impl<'a> Frame<'a> {
    fn entity(&self, id: u16) -> Option<&'a Fields> {
        self.current
            .entities
            .get(&id)
            .or_else(|| self.previous?.entities.get(&id))
            .or_else(|| self.game.baselines.get(&id))
            .map(Arc::as_ref)
    }

    fn actor_position(&self, frame: &Snapshot, actor: u16) -> Option<[f32; 3]> {
        if world::followed_id(&frame.player).unwrap_or(self.game.client_id) == actor {
            return Some(position(&frame.player));
        }
        let fields = frame.entities.get(&actor)?;
        (number(fields, "entity_type") == 1).then(|| position(fields))
    }

    // Only consider a visible trigger or one that left view on this frame.
    // The effect location is not a portal ID. Never pick the nearest of
    // several overlapping brushes or treat a spawn (TELEPORT_IN) as a use.
    fn unique_contact(&self, kind: u64, points: &[Option<[f32; 3]>]) -> Option<u16> {
        let previous = self
            .previous
            .into_iter()
            .flat_map(|frame| &frame.entities)
            .filter(|(id, _)| !self.current.entities.contains_key(id));
        let mut candidates =
            self.current
                .entities
                .iter()
                .chain(previous)
                .filter_map(|(&id, fields)| {
                    if number(fields, "entity_type") != kind {
                        return None;
                    }
                    let brush = self.game.brush(fields)?;
                    let offset = position(fields);
                    points
                        .iter()
                        .flatten()
                        .any(|&p| brush.overlaps_player(p, offset))
                        .then_some(id)
                });
        let id = candidates.next()?;
        candidates.next().is_none().then_some(id)
    }

    fn resolve(&self, row: &Value, id: u16) -> Option<(u16, Option<u16>, &'static str)> {
        let kind = row["object_type"].as_str()?;
        if kind == "Mover" {
            let before = self.previous?.entities.get(&id)?;
            let now = self.current.entities.get(&id)?;
            // A short trip can finish between two snapshots. The change
            // from pos1 to stationary pos2 is still an activation.
            if before.get("entity_type") == now.get("entity_type")
                && before.get("model_index") == now.get("model_index")
                && mover_state(self.game, id, before) == Some("Ready")
                && matches!(
                    mover_state(self.game, id, now),
                    Some("Activating" | "Active")
                )
            {
                // A mover trajectory does not carry the user or shooter's slot.
                return Some((id, None, "motion"));
            }
            return None;
        }
        let event = match kind {
            "Event" => row["name"].as_str()?,
            "Player"
                if row["new_events"].as_array().is_some_and(|events| {
                    events.iter().filter(|e| e["event"] == "JUMP_PAD").count() == 1
                }) =>
            {
                "JUMP_PAD"
            }
            "Player" => row["event"].as_str()?,
            _ => return None,
        };
        let actor = if kind == "Player" {
            id
        } else {
            u16::try_from(row["actor_id"].as_u64()?).ok()?
        };
        if actor >= MAX_CLIENTS {
            return None;
        }
        match event {
            "TELEPORT_OUT" if kind == "Event" => {
                let origin = position(self.current.entities.get(&id)?);
                let trigger = self.unique_contact(ET_TELEPORT_TRIGGER, &[Some(origin)])?;
                Some((trigger, Some(actor), "map bounds"))
            }
            "JUMP_PAD" => {
                // BG_TouchJumpPad stores the ID only in the touching player's
                // playerState. eventParm selects a sound, not a pad.
                let player = &self.current.player;
                let pad = number(player, "jump_pad_entity_id") as u16;
                if pad != 0 && world::followed_id(player).unwrap_or(self.game.client_id) == actor {
                    return (number(self.entity(pad)?, "entity_type") == ET_PUSH_TRIGGER)
                        .then_some((pad, Some(actor), "jump_pad_entity_id"));
                }
                let points = [
                    self.actor_position(self.current, actor),
                    self.previous
                        .and_then(|frame| self.actor_position(frame, actor)),
                ];
                let trigger = self.unique_contact(ET_PUSH_TRIGGER, &points)?;
                Some((trigger, Some(actor), "map bounds"))
            }
            _ => None,
        }
    }
}

impl Triggers {
    pub fn observe(
        &mut self,
        game: &GameState,
        current: &Snapshot,
        previous: Option<&Snapshot>,
        time: u32,
        player: &mut Value,
        changes: &mut [Value],
    ) {
        let frame = Frame {
            game,
            current,
            previous,
        };
        let mut seen = BTreeSet::new();
        for row in std::iter::once(player).chain(changes) {
            let Some(id) = row["entity_id"].as_u64().map(|n| n as u16) else {
                continue;
            };
            if let Some(last) = self.0.get(&id)
                && current
                    .entities
                    .get(&id)
                    .is_some_and(|fields| !last.matches(fields))
            {
                Arc::make_mut(&mut self.0).remove(&id);
            }
            if row["change"] == "REMOVE" || row["event_repeated"] == true {
                continue;
            }
            let Some((trigger, actor, source)) = frame.resolve(row, id) else {
                continue;
            };
            let Some(fields) = frame.entity(trigger) else {
                continue;
            };
            if !seen.insert((trigger, actor)) {
                continue;
            }
            let count = self
                .0
                .get(&trigger)
                .filter(|last| last.matches(fields))
                .map_or(1, |last| last.count + 1);
            Arc::make_mut(&mut self.0).insert(
                trigger,
                Activation {
                    kind: number(fields, "entity_type"),
                    model: number(fields, "model_index"),
                    count,
                    time,
                    actor: actor.map(|id| (id, game.player_name(id))),
                    source,
                },
            );
            if trigger != id {
                row["trigger_id"] = trigger.into();
                row["trigger_name"] = game.describe(trigger, fields, false).1.into();
            }
            row["trigger_match"] = source.into();
            row["activation_count"] = count.into();
        }
    }

    pub fn inspect(&self, game: &GameState, id: u16, fields: &Fields, view: &mut Value) {
        if view["object_type"] == "Mover" {
            let Some(state) = mover_state(game, id, fields) else {
                return;
            };
            view["mover_state"] = state.into();
        }
        let Some(last) = self.0.get(&id).filter(|last| last.matches(fields)) else {
            view["activation_count"] = 0.into();
            return;
        };
        view["activation_count"] = last.count.into();
        view["last_trigger_ms"] = last.time.into();
        view["last_match"] = last.source.into();
        if let Some((id, name)) = &last.actor {
            view["last_actor_id"] = (*id).into();
            view["last_actor"] = name.as_str().into();
        }
    }
}
