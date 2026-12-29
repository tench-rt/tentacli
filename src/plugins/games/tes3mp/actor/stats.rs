use super::super::decode::Stat;
use super::super::decode::handler;
use super::types::batch;
use serde_json::json;

handler!(|d| batch(d, |d| {
    // The array is one aggregate in health, magicka, fatigue order.
    Ok(json!({"stats": d.record::<[Stat; 3], 60>("stats", false)?}))
}));
