use anyhow::Result;
use binrw::BinRead;
use serde::Serialize;
use serde_json::{Value, json};

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Fields;
use crate::plugins::games::mindustry::world::World;

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stack {
    // Content ID looked up in the item table supplied by this world.
    item: u16,
    // Quantity shared across the cores of this team.
    amount: i32,
}

pub fn items(fields: &mut Fields<'_>, prefix: &str, world: &World) -> Result<Value> {
    // ItemModule.write sends only positive stacks. Item IDs are remapped
    // through the current map's content header, including in offline replay.
    let count = fields.field::<u16>(&format!("{prefix}items_count"))?;
    let mut items = vec![];
    for index in 0..count {
        let stack = fields.record::<Stack>(&format!("{prefix}items/{index}/"))?;
        let mut item = serde_json::to_value(&stack)?;
        item["name"] = json!(world.name(0, stack.item));
        items.push(item);
    }
    Ok(Value::Array(items))
}
