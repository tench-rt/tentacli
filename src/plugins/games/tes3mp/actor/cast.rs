use super::super::{combat, decode::handler};
use super::types::batch;

// PacketActorCast repeats the combat fields for each reference in the cell.
handler!(|d| batch(d, |d| combat::cast(d, false)));
