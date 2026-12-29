use std::collections::BTreeSet;
use std::sync::Arc;

use super::super::{
    delta::read_delta,
    state::{Snapshot, State},
    stream::Stream,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

pub(super) fn table(state: &State, id: u16, custom: bool) -> &'static str {
    if custom {
        "custom_entity_state_t"
    } else if state.player(id) {
        "entity_state_player_t"
    } else {
        "entity_state_t"
    }
}

// SV_WriteDeltaHeader overloads its first bit: consecutive entity in a
// full snapshot, removal in a delta. Otherwise an index is absolute (11
// bits) or relative to the preceding transmitted index (6 bits).
fn header(d: &mut Stream, path: &str, previous: u16, full: bool) -> Result<(u16, bool)> {
    let first = d.take(1)? != 0;
    let start = d.bit;
    let id = if full && first {
        previous + 1
    } else if d.take(1)? != 0 {
        d.take(11)? as u16
    } else {
        previous + d.take(6)? as u16
    };
    ensure!(
        id > previous && id < 2048,
        "Invalid entity ordering at {id}"
    );
    let start = if full && first { start - 1 } else { start };
    d.mark(&format!("{path}/entity_id"), start);
    Ok((id, !full && first))
}

pub(super) fn snapshot(
    d: &mut Stream,
    s: &mut State,
    count: u16,
    from: Option<u8>,
) -> Result<Value> {
    ensure!(count <= 2048, "Invalid entity count {count}");
    let (mut entities, mut owner_ids) = if let Some(base) = from {
        let frame = s
            .frames
            .iter()
            .rev()
            .find(|f| {
                f.sequence as u8 == base && s.sequence > f.sequence && s.sequence - f.sequence < 256
            })
            .with_context(|| format!("Missing delta base {base} for sequence {}", s.sequence))?;
        (frame.entities.clone(), frame.owner_ids.clone())
    } else {
        Default::default()
    };
    let previous = s.frames.back();
    let older_base = previous
        .zip(from)
        .is_some_and(|(frame, base)| frame.sequence as u8 != base);
    let mut transmitted = BTreeSet::new();
    let mut last = 0;
    let mut rows = Vec::new();
    let mut explicit_removals = BTreeSet::new();
    let mut resolved_slots = Vec::new();
    while d.peek(16)? != 0 {
        let path = format!("updates/{}", rows.len());
        let (id, removed) = header(d, &path, last, from.is_none())?;
        last = id;
        if older_base {
            transmitted.insert(id);
        }
        let old = previous.and_then(|frame| frame.entities.get(&id));
        let mut row = json!({"entity_id":id});
        if removed {
            let base = entities.remove(&id);
            owner_ids.remove(&id);
            s.describe_entity(id, old.or(base.as_ref()).map(AsRef::as_ref), &mut row);
            if old.is_some() {
                explicit_removals.insert(id);
            } else {
                // A second delta against the same base can repeat a removal.
                // Never retire an already absent object a second time.
                row["unchanged"] = json!(true);
                row.as_object_mut().unwrap().remove("object_id");
            }
            row["removed"] = json!(true);
            rows.push(row);
            continue;
        }
        let custom = d.number(&format!("{path}/custom"), 1)? != 0;
        row["custom"] = json!(custom);
        let instance = if !s.instanced.is_empty() && d.take(1)? != 0 {
            let index = d.number(&format!("{path}/instance"), 6)? as usize;
            row["instance"] = json!(index);
            Some(
                s.instanced
                    .get(index)
                    .context("Invalid instance baseline")?,
            )
        } else {
            None
        };
        // Full packets can reuse one of the last 63 already-decoded
        // entities. The distance counts records, not entity numbers.
        let prior = if from.is_none() && instance.is_none() && d.take(1)? != 0 {
            let offset = d.number(&format!("{path}/prior"), 6)? as usize;
            row["prior"] = json!(offset);
            ensure!(
                offset > 0 && offset <= entities.len(),
                "Invalid baseline distance"
            );
            entities.values().rev().nth(offset - 1)
        } else {
            None
        };
        let base = entities
            .get(&id)
            .or(instance)
            .or(prior)
            .or_else(|| s.baselines.get(&id));
        let mut current = base.cloned().unwrap_or_default();
        let fields = read_delta(d, s, table(s, id, custom), &format!("{path}/fields"))?;
        if !fields.is_empty() {
            Arc::make_mut(&mut current).extend(fields.clone());
        }
        row["fields"] = Value::Object(fields);
        s.describe_entity(id, Some(&current), &mut row);
        let new_occupant = s.players.get(&id).is_some_and(|p| p.awaiting_entity);
        if new_occupant {
            resolved_slots.push(id);
        }
        row["appeared"] = json!(old.is_none() || new_occupant);
        if !new_occupant && old.is_some_and(|value| value == &current) {
            row["unchanged"] = json!(true);
        }
        if s.player(id) && s.players.get(&id).is_none_or(|p| p.name.is_empty()) {
            row["unnamed"] = json!(true);
        }
        if let Some(xyz) = State::position(&current) {
            row["position"] = json!(xyz);
        }
        // A weapon can remain on the ground after its owner disconnects.
        // Keep the original player identity even across full snapshots.
        if let Some(slot) = s.owner_slot(&current) {
            let source = previous
                .and_then(|frame| frame.owner_ids.get(&id))
                .or_else(|| owner_ids.get(&id))
                .copied()
                .filter(|&source| source as u16 == slot)
                .unwrap_or_else(|| s.id(slot));
            owner_ids.insert(id, source);
        } else {
            owner_ids.remove(&id);
        }
        entities.insert(id, current);
        rows.push(row);
    }
    d.take(16)?;
    ensure!(
        entities.len() == usize::from(count),
        "Snapshot expected {count} entities, reconstructed {}",
        entities.len()
    );
    // Delta frames can select an earlier base after a delayed ACK. Omitted
    // entries then inherit the selected state even if the last displayed
    // frame was different. Only the base byte describes that change on wire.
    let mut inherited = Vec::new();
    let mut omitted = Vec::new();
    if let Some(previous) = previous {
        if older_base {
            for (&id, current) in &entities {
                let old = previous.entities.get(&id);
                if transmitted.contains(&id)
                    || old.is_some_and(|v| Arc::ptr_eq(v, current) || v == current)
                    || s.vacant.contains(&id)
                {
                    continue;
                }
                let position = State::position(current);
                let mut row = json!({
                    "entity_id":id, "position":position,
                    "appeared":old.is_none(),
                    "moved":position!=old.and_then(|fields|State::position(fields))
                });
                s.describe_entity(id, Some(current), &mut row);
                inherited.push(row);
            }
        }
        // A replacement full frame can omit objects without explicit removals.
        for (&id, fields) in &previous.entities {
            if !entities.contains_key(&id) && !explicit_removals.contains(&id) {
                let mut row = json!({"entity_id":id});
                s.describe_entity(id, Some(fields), &mut row);
                omitted.push(row);
                explicit_removals.insert(id);
            }
        }
    }
    for id in resolved_slots {
        if let Some(player) = Arc::make_mut(&mut s.players).get_mut(&id) {
            player.awaiting_entity = false;
        }
    }
    for id in explicit_removals {
        // A dead player can leave the snapshot without leaving the server.
        // Player lifetimes end only on svc_updateuserinfo.
        if !s.player(id) {
            s.retire(id);
        }
    }
    s.frames.push_back(Arc::new(Snapshot {
        sequence: s.sequence,
        entities,
        owner_ids,
    }));
    // Bound the local cache to the server's 64-frame update window.
    while s.frames.len() > 64 {
        s.frames.pop_front();
    }
    s.want_full = false;
    let mut value = json!({"count":count,"updates":rows});
    if let Some(base) = from {
        value["from"] = json!(base);
    }
    if !omitted.is_empty() {
        value["omitted"] = json!(omitted);
    }
    if !inherited.is_empty() {
        value["inherited"] = Value::Array(inherited);
    }
    Ok(value)
}
