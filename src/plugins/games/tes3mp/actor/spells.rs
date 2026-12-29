use super::super::{combat, decode::handler};
use super::types::batch;

// PacketActorSpellsActive repeats the combat fields for each reference in the cell.
handler!(|d| batch(d, combat::spells));
