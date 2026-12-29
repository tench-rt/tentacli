use super::super::decode::handler;
use super::types::stats;

handler!(|d| {
    // ESM::CreatureStats stores health, magicka, fatigue in that order.
    stats::<3, 60>(d, "dynamic_stats")
});
