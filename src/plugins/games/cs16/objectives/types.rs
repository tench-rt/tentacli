use crate::plugins::games::cs16::{
    Game,
    goldsrc::state::State,
    objects::{BOMB, HOSTAGES},
};
use serde_json::{Value, json};

#[derive(Clone, Default)]
pub(in crate::plugins::games::cs16) struct Hostage {
    pub radar: Option<[f32; 3]>,
    pub reported: u32,
    entity: Option<u64>,
}

impl Hostage {
    pub fn linked_entity(&self, state: &State) -> Option<u64> {
        let id = self.entity?;
        let key = id as u16;
        (state.id(key) == id && state.kind(key) == "Hostage").then_some(id)
    }

    pub fn position(&self, state: &State) -> Option<[f32; 3]> {
        self.linked_entity(state)
            .and_then(|id| state.fields(id as u16))
            .and_then(State::position)
            .or(self.radar)
    }

    pub fn begin_round(&mut self, state: &State) -> bool {
        // CHostage::RePosition moves the same edict back to its spawn.
        // Old radar samples alone cannot tell us its new position.
        if self.reported != state.sequence {
            self.radar = None;
        }
        self.linked_entity(state).is_some() || self.radar.is_some()
    }
}

impl Game {
    // HostagePos carries a radar number, not an engine index. In the
    // cs_office capture radar 1 and edict 66 share (1784,734,-159.875).
    // Only associate an unambiguous exact match to the hostage model
    // in the same frame. Keep the two protocol identifiers distinct.
    pub fn match_hostages(&mut self, state: &State) {
        if self.hostages.is_empty() {
            return;
        }
        let Some(frame) = state.frames.back().filter(|f| f.sequence == state.sequence) else {
            return;
        };
        let mut matches = Vec::new();
        for (&number, marker) in &self.hostages {
            if marker.reported != state.sequence || marker.linked_entity(state).is_some() {
                continue;
            }
            let Some(point) = marker.radar else {
                continue;
            };
            if self
                .hostages
                .iter()
                .any(|(&n, h)| n != number && h.radar == Some(point))
            {
                continue;
            }
            let mut candidates = frame.entities.iter().filter(|(key, fields)| {
                state.kind_for(**key, Some(fields)) == "Hostage"
                    && State::position(fields) == Some(point)
            });
            if let Some((&key, _)) = candidates.next()
                && candidates.next().is_none()
            {
                let id = state.id(key);
                if self.hostages.values().all(|h| h.entity != Some(id)) {
                    matches.push((number, id));
                }
            }
        }
        for (number, id) in matches {
            if let Some(h) = self.hostages.get_mut(&number) {
                h.entity = Some(id);
            }
        }
    }

    pub fn relate_objectives(&self, state: &State, packet: &mut Value) {
        let carrier = self.bomb.as_ref().and_then(|b| b.carrier);
        if self.hostages.is_empty() && carrier.is_none() {
            return;
        }
        for key in ["updates", "inherited"] {
            for row in packet
                .get_mut(key)
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let Some(id) = row["object_id"].as_u64() else {
                    continue;
                };
                if carrier.is_some_and(|slot| state.id(slot) == id) {
                    row["bomb_object_id"] = json!(state.id(BOMB));
                    row["bomb_kind"] = json!("Objective");
                }
                if let Some((&n, _)) = self
                    .hostages
                    .iter()
                    .find(|(_, h)| h.entity == Some(id) && h.linked_entity(state) == Some(id))
                {
                    row["hostage_object_id"] = json!(state.id(HOSTAGES + u16::from(n)));
                    row["hostage_kind"] = json!("Objective");
                    row["hostage_number"] = json!(n);
                }
            }
        }
    }
}
