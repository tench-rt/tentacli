mod change_biome;
mod change_object;
mod change_objects;
mod change_tile;
mod change_wire;
mod damage;
mod damaged_tile_entity;
mod damaged_tile_removed;
mod entity;
mod entity_error;
mod entity_event;
mod entity_network_fields;
mod hit_object;
mod interact;
mod logic_gate_output_update;
mod logic_gate_update;
mod oe_inventory_name_update;
mod oe_progress_update;
mod oe_use_update;
mod oe_use_update_full;
mod place_logic_gate;
mod place_object;
mod place_tile;
mod play_object_damage_sound;
mod switched;
mod tile_damage;
mod tile_destroyed;
mod trap_triggered;
pub(super) mod types;
mod wire_handler_update;

use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct ObjectProcessor;

impl Processor for ObjectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match u16::try_from(opcode)? {
            Opcode::DAMAGED_TILE_ENTITY => vec![Box::new(damaged_tile_entity::Handler)],
            Opcode::DAMAGED_TILE_REMOVED => vec![Box::new(damaged_tile_removed::Handler)],
            Opcode::TILE_DAMAGE => vec![Box::new(tile_damage::Handler)],
            Opcode::OBJECT_DAMAGE => vec![Box::new(damage::Handler)],
            Opcode::TILE_DESTROYED => vec![Box::new(tile_destroyed::Handler)],
            Opcode::HIT_OBJECT => vec![Box::new(hit_object::Handler)],
            Opcode::CHANGE_OBJECT => vec![Box::new(change_object::Handler)],
            Opcode::CHANGE_OBJECTS => vec![Box::new(change_objects::Handler)],
            Opcode::PLACE_OBJECT => vec![Box::new(place_object::Handler)],
            Opcode::CHANGE_TILE => vec![Box::new(change_tile::Handler)],
            Opcode::PLACE_TILE => vec![Box::new(place_tile::Handler)],
            Opcode::PLACE_LOGIC_GATE => vec![Box::new(place_logic_gate::Handler)],
            Opcode::CHANGE_BIOME => vec![Box::new(change_biome::Handler)],
            Opcode::LOGIC_GATE_UPDATE => vec![Box::new(logic_gate_update::Handler)],
            Opcode::LOGIC_GATE_OUTPUT_UPDATE => vec![Box::new(logic_gate_output_update::Handler)],
            Opcode::CHANGE_WIRE => vec![Box::new(change_wire::Handler)],
            Opcode::OBJECT_SWITCHED => vec![Box::new(switched::Handler)],
            Opcode::PLAY_OBJECT_DAMAGE_SOUND => vec![Box::new(play_object_damage_sound::Handler)],
            Opcode::OBJECT_INTERACT => vec![Box::new(interact::Handler)],
            Opcode::OBJECT_ENTITY => vec![Box::new(entity::Handler)],
            Opcode::OBJECT_ENTITY_NETWORK_FIELDS => vec![Box::new(entity_network_fields::Handler)],
            Opcode::OBJECT_ENTITY_EVENT => vec![Box::new(entity_event::Handler)],
            Opcode::OE_INVENTORY_NAME_UPDATE => vec![Box::new(oe_inventory_name_update::Handler)],
            Opcode::OE_PROGRESS_UPDATE => vec![Box::new(oe_progress_update::Handler)],
            Opcode::OBJECT_ENTITY_ERROR => vec![Box::new(entity_error::Handler)],
            Opcode::WIRE_HANDLER_UPDATE => vec![Box::new(wire_handler_update::Handler)],
            Opcode::OE_USE_UPDATE => vec![Box::new(oe_use_update::Handler)],
            Opcode::OE_USE_UPDATE_FULL => vec![Box::new(oe_use_update_full::Handler)],
            Opcode::TRAP_TRIGGERED => vec![Box::new(trap_triggered::Handler)],
            _ => vec![],
        })
    }
}
