//! Keep only player visibility changes. Update blocks can remove and then
//! recreate the same GUID in a single packet, before ObjectMap is committed.
use serde_json::{Map, Value};
use std::collections::HashMap;

use super::types::movement::{Movement, ObjectUpdateFlags};
use super::update_object::{Block, BlockType};
use super::{ObjectTypeId, PackedGuid, object_names, objects};
use crate::client::CtxMap;

fn is_self(movement: Option<&Movement>) -> bool {
    movement.is_some_and(|m| m.object_update_flags.contains(ObjectUpdateFlags::SELF))
}

pub(super) fn nearby(ctx: &CtxMap, guid: PackedGuid) -> bool {
    objects(ctx)
        .and_then(|map| map.get(&guid))
        .is_some_and(|obj| {
            obj.object_type_id == ObjectTypeId::Player && !is_self(obj.movement.as_ref())
        })
}

#[derive(Default)]
pub(super) struct Changes {
    paths: Vec<String>,
    names: Map<String, Value>,
}

impl Changes {
    pub fn collect(ctx: &CtxMap, blocks: &[Block]) -> Self {
        let mut result = Self::default();
        let mut seen = HashMap::new();
        let mut changed = |guid: PackedGuid, visible: bool| {
            let previous = seen
                .get(&guid)
                .copied()
                .unwrap_or_else(|| nearby(ctx, guid));
            if guid.is_default() || previous == visible {
                return false;
            }
            seen.insert(guid, visible);
            if let Some(player) = object_names(ctx).and_then(|names| names.player(guid)) {
                result
                    .names
                    .insert(guid.0.to_string(), player.name().into());
            }
            true
        };
        for (i, block) in blocks.iter().enumerate() {
            match block.block_type {
                BlockType::CreateObject | BlockType::CreateObject2
                    if block.object_type_id == Some(ObjectTypeId::Player)
                        && !is_self(block.movement.as_ref()) =>
                {
                    if let Some(id) = block.guid
                        && changed(id, true)
                    {
                        result.paths.push(format!("blocks/{i}/guid"));
                    }
                }
                BlockType::OutOfRangeObjects => {
                    for (j, &id) in block.guids.iter().enumerate() {
                        if changed(id, false) {
                            result.paths.push(format!("blocks/{i}/guids/{j}"));
                        }
                    }
                }
                _ => {}
            }
        }
        result
    }

    pub fn annotate(self, json: &mut Value) {
        if !self.paths.is_empty() {
            // Reference the existing wire fields rather than duplicating GUIDs.
            json["player_changes"] = self.paths.into();
        }
        if !self.names.is_empty() {
            json["object_names"] = Value::Object(self.names);
        }
    }
}
