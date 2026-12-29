use anyhow::{Result, ensure};
use std::sync::Arc;

use crate::plugins::games::openarena::decode::Decoder;
use crate::plugins::games::openarena::delta;
use crate::plugins::games::openarena::world::{GameState, WORLD};

// SVC_BASELINE starts with the ten-bit entity number. Keep the delta in
// the new map until all possible camera targets have been read.
pub(super) fn read(
    d: &mut Decoder,
    start: usize,
    game: &mut GameState,
    baseline_ids: &mut Vec<u16>,
) -> Result<()> {
    let key = format!("baselines/{}", baseline_ids.len());
    baseline_ids.push(d.field_from(&key, start, |d| {
        // Map-local entity number used for later deltas. 1022 denotes the world and 1023 ends
        // a snapshot entity list. Neither is a baseline slot.
        let id = d.number("entity_id", 10)? as u16;
        ensure!(
            id < WORLD && !game.baselines.contains_key(&id),
            "Invalid entity baseline {id}"
        );
        // CL_ParseGamestate reads this delta against a zeroed entity. Keep it as the starting
        // state for entities newly entering a snapshot.
        let state = delta::entity(d)?.ok_or_else(|| anyhow::anyhow!("Removed baseline {id}"))?;
        game.baselines.insert(id, Arc::new(state));
        Ok(id)
    })?);
    Ok(())
}
