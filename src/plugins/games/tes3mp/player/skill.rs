use super::super::decode::handler;
use super::types::stats;

handler!(|d| {
    // All 27 skills form one byte-reversed StatState array for a full update.
    stats::<27, 540>(d, "skills")
});
