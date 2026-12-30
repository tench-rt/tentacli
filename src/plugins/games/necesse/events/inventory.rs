use super::super::opcodes::Opcode as Op;
use super::types::Entry;
use serde_json::{Value, json};

// The packet contains only occupied slots. Key them by the actual slot
// number so an insert or delete doesn't move unrelated fields in history.
fn replace(part: &mut Value, data: &Value) {
    part["size"] = data["size"].clone();
    let mut slots = json!({});
    for item in data["slots"].as_array().into_iter().flatten() {
        slots[item["slot_index"].to_string()] = item.clone();
    }
    part["slots"] = slots;
    if let Some(proxies) = data["proxies"].as_array() {
        let mut refs = json!({});
        for proxy in proxies {
            refs[proxy["inventory_slot"].to_string()] = proxy["other_set"].clone();
        }
        part["proxies"] = refs;
    }
}

impl Entry {
    fn player_inventory(&mut self, data: &Value) {
        // PlayerInventoryManager.refreshInventoryIDs assigns IDs to each
        // category across all sets before moving to the next category.
        let mut parts = json!({});
        let mut index = 0;
        let mut add = |section: &str, set: Option<usize>, data: &Value| {
            let part = &mut parts[index.to_string()];
            index += 1;
            part["section"] = section.into();
            if let Some(set) = set {
                part["set"] = set.into();
            }
            replace(part, data);
        };
        for key in ["drag", "main"] {
            add(key, None, &data[key]);
        }
        for key in ["armor", "cosmetic", "trinkets", "equipment"] {
            for (set, part) in data[key].as_array().into_iter().flatten().enumerate() {
                add(key, Some(set), part);
            }
        }
        for key in ["trash", "cloud", "party"] {
            add(key, None, &data[key]);
        }
        self.state["inventory"] = parts;
        self.state["equipment_set"] = data["selected_set"].clone();
        self.state["total_sets"] = data["sets"].clone();
    }

    pub(super) fn inventory(&mut self, op: u16, v: &Value) {
        // MobInventory has just one partition, with no wire ID.
        let id = v["inventory_id"].as_u64().unwrap_or(0).to_string();
        match op {
            Op::PLAYER_GENERAL if v["spawn"].get("inventory").is_some() => {
                self.player_inventory(&v["spawn"]["inventory"]);
            }
            Op::PLAYER_INVENTORY => self.player_inventory(&v["inventory"]),
            Op::PLAYER_INVENTORY_PART | Op::MOB_INVENTORY => {
                replace(&mut self.state["inventory"][id], &v["inventory"]);
            }
            Op::PLAYER_INVENTORY_SLOT | Op::MOB_INVENTORY_UPDATE => {
                let slots = &mut self.state["inventory"][id]["slots"];
                let key = v["inventory_slot"].to_string();
                if v["stack"]["item_id"] == -1 {
                    if let Some(current) = slots.as_object_mut() {
                        current.remove(&key);
                    }
                } else {
                    let mut item = v["stack"].clone();
                    item["slot_index"] = v["inventory_slot"].clone();
                    slots[key] = item;
                }
            }
            Op::PLAYER_INVENTORY_SET_PROXY => {
                self.state["inventory"][id]["proxies"][v["inventory_slot"].to_string()] =
                    v["proxy_set"].clone();
            }
            _ => {}
        }
    }
}
