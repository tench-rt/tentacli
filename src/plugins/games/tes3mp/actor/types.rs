use super::super::decode::Decoder;
use anyhow::{Result, ensure};
use serde_json::{Value, json};

// ActorPacket::PacketHeader gives one source cell for the entire batch.
// Only PacketActorList carries the base ID before each pair of numbers.
pub(super) fn header(d: &mut Decoder<'_>) -> Result<(Value, usize)> {
    let cell = d.cell("cell")?;
    let count = d.count()?;
    ensure!(count <= 3000, "TES3MP ActorPacket exceeds maxActors");
    Ok((cell, count))
}

pub(super) fn batch(
    d: &mut Decoder<'_>,
    mut read: impl FnMut(&mut Decoder<'_>) -> Result<Value>,
) -> Result<Value> {
    let (cell, count) = header(d)?;
    let actors = d.array("actors", count, |d, _| {
        // Placed actors have a plugin reference. Spawned actors have an
        // mp_num allocated by the server, instead of a content file index.
        let mut actor = json!({"ref_num": d.u32("ref_num")?, "mp_num": d.u32("mp_num")?});
        if let Value::Object(fields) = read(d)? {
            actor.as_object_mut().unwrap().extend(fields);
        }
        Ok(actor)
    })?;
    Ok(json!({"cell": cell, "count": count, "actors": actors}))
}
