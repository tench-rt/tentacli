use serde_json::{Value, json};

use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{Key, World};

// Equipment and chest contents occupy slots inside an owner. They must
// never alias an unrelated dropped item's Main.item index.
pub(super) fn set_slot(
    world: &mut World,
    owner: Key,
    row: &mut Value,
    slot: u16,
    item_type: i16,
    stack: i16,
) {
    world.reference(owner, row);
    let id = world.id(owner);
    let card = world.objects.entry(id).or_insert_with(|| {
        json!({
            "object_id": id, "kind":row["kind"], "name":row["name"]
        })
    });
    if !card["inventory"].is_object() {
        card["inventory"] = json!({});
    }
    let key = slot.to_string();
    let Some(inventory) = card["inventory"].as_object_mut() else {
        return;
    };
    if item_type == 0 || stack <= 0 {
        if let Some(old) = inventory.remove(&key) {
            row["previous_item"] = old["item_name"].clone();
        } else {
            // Vanilla synchronizes every empty slot at join.
            row["change"] = "unchanged".into();
        }
    } else {
        row["item_name"] = catalog::item(item_type).into();
        let item = json!({"item_type":item_type,"item_name":row["item_name"],"stack":stack,"prefix":row["prefix"]});
        if inventory.get(&key) == Some(&item) {
            row["change"] = "unchanged".into();
        }
        inventory.insert(key, item);
    }
}
