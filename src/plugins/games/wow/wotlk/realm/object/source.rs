use serde_json::{Map, Value};

use super::types::movement::SplineFlags;
use super::{Object, ObjectTypeId, PackedGuid, object_names, objects};
use crate::client::{CtxMap, ObjectRow, ObjectSource};

pub fn source() -> ObjectSource {
    ObjectSource {
        list,
        inspect,
        is_id,
        type_label: |key, value| {
            (key == "object_type_id").then_some(if value == "Unit" { "NPC" } else { value })
        },
    }
}

fn is_id(field: &str, id: u64) -> bool {
    id != 0
        && (field.ends_with("_guid")
            || field.ends_with("_guids")
            || matches!(
                field,
                "guid"
                    | "guids"
                    | "target"
                    | "unit_target"
                    | "gameobject_target"
                    | "item_target"
                    | "corpse_target"
                    | "minipet_target"
                    | "source_transport"
                    | "dest_transport"
                    | "Guid"
                    | "Owner"
                    | "Party"
                    | "Caster"
                    | "Target"
                    | "Contained"
                    | "Creator"
                    | "Giftcreator"
                    | "Charm"
                    | "Summon"
                    | "Critter"
                    | "CharmedBy"
                    | "SummonedBy"
                    | "CreatedBy"
                    | "ChannelObject"
                    | "DuelArbiter"
                    | "Farsight"
                    | "InvSlot"
                    | "PackSlot"
                    | "BankSlot"
                    | "BankBagSlot"
                    | "VendorBuybackSlot"
                    | "KeyringSlot"
                    | "CurrencyTokenSlot"
                    | "Slot"
            ))
}

fn kind(object: &Object) -> &'static str {
    match object.object_type_id {
        ObjectTypeId::None => "Unknown",
        ObjectTypeId::Object => "Object",
        ObjectTypeId::Item => "Item",
        ObjectTypeId::Container => "Container",
        ObjectTypeId::Unit if object.as_unit().and_then(|u| u.pet_number()).is_some() => "Pet",
        ObjectTypeId::Unit => "NPC",
        ObjectTypeId::Player => "Player",
        ObjectTypeId::GameObject => "GameObject",
        ObjectTypeId::DynamicObject => "DynamicObject",
        ObjectTypeId::Corpse => "Corpse",
    }
}

fn row(object: &Object, names: Option<&super::ObjectNameRegistry>) -> ObjectRow {
    ObjectRow {
        id: object.guid.0,
        kind: kind(object),
        name: names
            .and_then(|names| names.name_for(object))
            .map(str::to_owned)
            .or_else(|| object.entry_id().map(|entry| format!("Entry #{entry}")))
            .unwrap_or_default(),
        position: object.position().map(|point| [point.x, point.y, point.z]),
    }
}

fn list(ctx: &CtxMap) -> Vec<ObjectRow> {
    let Some(objects) = objects(ctx) else {
        return Vec::new();
    };
    let names = object_names(ctx);
    objects.values().map(|object| row(object, names)).collect()
}

pub(in super::super) fn lookup(ctx: &CtxMap, id: u64) -> Option<(ObjectRow, Value)> {
    let object = objects(ctx)?.get(&PackedGuid(id))?;
    Some((row(object, object_names(ctx)), inspect(ctx, id)?))
}

fn inspect(ctx: &CtxMap, id: u64) -> Option<Value> {
    let object = objects(ctx)?.get(&PackedGuid(id))?;
    let mut state = Map::new();
    if let Some(name) = object_names(ctx).and_then(|names| names.name_for(object)) {
        state.insert("name".into(), name.into());
    }
    state.insert("object_type".into(), kind(object).into());
    let mut fields = Map::new();
    add_fields(&mut fields, serde_json::to_value(object).ok()?);
    // WotLK sends a zero vector instead of a destination for a looping route.
    if let Some(movement) = &object.movement
        && let Some(spline) = &movement.spline_info
        && spline.spline_flags.contains(SplineFlags::CYCLIC)
    {
        fields.shift_remove("destination");
    }
    for key in [
        "guid",
        "position",
        "direction",
        "destination",
        "move_flags",
        "unit",
    ] {
        if let Some(value) = fields.shift_remove(key) {
            state.insert(key.into(), value);
        }
    }
    state.extend(fields);
    Some(Value::Object(state))
}

// Keep stable, distinct paths for the observer. Packet JSON and byte offsets
// still use the original WotLK field names.
fn add_fields(fields: &mut Map<String, Value>, value: Value) {
    let Value::Object(entries) = value else {
        return;
    };
    for (name, mut value) in entries {
        if value.is_null() || value.as_object().is_some_and(Map::is_empty) {
            continue;
        }
        let key = match name.as_str() {
            "movement" | "movement_info" | "location" => {
                add_fields(fields, value);
                continue;
            }
            "spline_info" => {
                add_spline(fields, value);
                continue;
            }
            "object_update_flags" => "update_flags",
            "movement_flags" => "move_flags",
            "movement_extra_flags" => "extra_flags",
            "movement_speed" => "speed",
            "time" => "move_time_ms",
            "fall_time" => "fall_time_ms",
            "point" => "position",
            "taxi_info" => "taxi",
            "jump_info" => "jump",
            other => other.strip_suffix("_fields").unwrap_or(other),
        };
        if key.ends_with("_flags") && value == "" {
            value = "NONE".into();
        }
        fields.insert(key.into(), value);
    }
}

fn add_spline(fields: &mut Map<String, Value>, value: Value) {
    let Value::Object(mut entries) = value else {
        return;
    };
    let path = entries.shift_remove("path");
    let mut spline = Map::new();
    for (name, mut value) in entries {
        let key = match name.as_str() {
            "final_destination" => {
                fields.insert("destination".into(), value);
                continue;
            }
            "spline_flags" => {
                if value == "" {
                    value = "NONE".into();
                }
                "flags"
            }
            "spline_id" => "id",
            "nodes_count" => "nodes",
            "time_passed" => "elapsed_ms",
            "duration" => "duration_ms",
            "evaluation_mode" => "mode",
            "parabolic_start_time" => "start_ms",
            other => other,
        };
        spline.insert(key.into(), value);
    }
    fields.insert("spline".into(), Value::Object(spline));
    if let Some(Value::Array(points)) = path {
        // The two nodes of a direct route duplicate the origin and destination.
        let direct = points.len() == 2
            && points.first() == fields.get("position")
            && points.last() == fields.get("destination");
        if !direct {
            fields.insert("path".into(), points.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn object_filter_handles_packed_guids_arrays_and_nested_updates() {
        let source = source();
        let guid = 0xff12_0000_0000_0123_u64;
        let data = json!({"blocks":[{"guid":guid, "update_data":{"unit_fields":{"Target":9}}},
            {"guids":[12, 34]}], "spell_id":77, "hit_guids":[18, 19]});
        assert_eq!(source.selected_id(&data, "blocks/0"), None);
        assert_eq!(source.selected_id(&data, "blocks/0/guid"), Some(guid));
        assert_eq!(
            source.selected_id(&data, "blocks/0/update_data/unit_fields/Target"),
            Some(9)
        );
        assert_eq!(source.selected_id(&data, "blocks/1/guids/1"), Some(34));
        assert_eq!(source.selected_id(&data, "spell_id"), None);
        for id in [guid, 9, 12, 34, 18, 19] {
            assert!(source.mentions(&data, id));
        }
        assert!(!source.mentions(&data, 77));
    }
}
