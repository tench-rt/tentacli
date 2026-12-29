use anyhow::{Result, ensure};
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Fields;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct JunctionSlot {
    // DirectionalItemBuffer.BufferItem packs 48 bits into a big-endian long.
    reserved: u16,
    // Simulation tick when the item entered this lane.
    entered: f32,
    item: u16,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct BridgeSlot {
    // ItemBuffer.TimeItem puts the timestamp in the high 32 bits.
    entered: f32,
    item: u16,
    // ItemBuffer.accept(item) writes -1 when there is no extra item data.
    data: i16,
}

pub(super) fn read(
    fields: &mut Fields<'_>,
    prefix: &str,
    world: &World,
    junction: bool,
) -> Result<Value> {
    let mut buffers = vec![];
    // A junction has four independent queues in Geometry.d4 order. A buffered
    // bridge has a single queue, in addition to the items waiting in ItemModule.
    for i in 0..if junction { 4 } else { 1 } {
        let path = format!("{prefix}buffers/{i}/");
        let used = fields.field::<u8>(&format!("{path}used"))?;
        let capacity = fields.field::<u8>(&format!("{path}capacity"))?;
        ensure!(used <= capacity, "Invalid Mindustry item buffer");
        let mut entries = vec![];
        for j in 0..used {
            let slot = format!("{path}entries/{j}/");
            let mut item = json!({});
            let code = if junction {
                fields.append::<JunctionSlot>(&slot, &mut item)?.item
            } else {
                fields.append::<BridgeSlot>(&slot, &mut item)?.item
            };
            item["name"] = json!(world.name(0, code));
            entries.push(item);
        }
        // Both serializers write every slot. Vacant slots can still contain old IDs.
        fields.take(usize::from(capacity - used) * 8)?;
        buffers.push(json!({"used":used,"capacity":capacity,"entries":entries}));
    }
    Ok(Value::Array(buffers))
}
