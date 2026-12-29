mod add_resource;
mod delete_art;
mod new_animation;
mod new_art;
mod new_hues;
mod new_terrain;
mod resource_data;
mod resource_query;
mod resource_tile_data;
mod resource_versions;
mod send_resources;
mod update_animation;
mod update_art;
mod update_hues;
mod update_statics;
mod update_terrain;
mod update_terrain_data;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct ResourceProcessor;

impl Processor for ResourceProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match handler(u8::try_from(opcode)?) {
            Some(handler) => vec![handler],
            None => vec![],
        })
    }
}

pub(super) fn handler(opcode: u8) -> Option<Box<dyn Inspect>> {
    Some(match opcode {
        Opcode::ADD_RESOURCE => Box::new(add_resource::Handler),
        Opcode::RESOURCE_TILE_DATA => Box::new(resource_tile_data::Handler),
        Opcode::RESOURCE_VERSIONS => Box::new(resource_versions::Handler),
        Opcode::UPDATE_STATICS => Box::new(update_statics::Handler),
        Opcode::UPDATE_TERRAIN => Box::new(update_terrain::Handler),
        Opcode::UPDATE_TERRAIN_DATA => Box::new(update_terrain_data::Handler),
        Opcode::UPDATE_ART => Box::new(update_art::Handler),
        Opcode::UPDATE_ANIMATION => Box::new(update_animation::Handler),
        Opcode::UPDATE_HUES => Box::new(update_hues::Handler),
        Opcode::NEW_ART => Box::new(new_art::Handler),
        Opcode::NEW_TERRAIN => Box::new(new_terrain::Handler),
        Opcode::NEW_ANIMATION => Box::new(new_animation::Handler),
        Opcode::NEW_HUES => Box::new(new_hues::Handler),
        Opcode::DELETE_ART => Box::new(delete_art::Handler),
        Opcode::RESOURCE_QUERY => Box::new(resource_query::Handler),
        Opcode::RESOURCE_DATA => Box::new(resource_data::Handler),
        Opcode::SEND_RESOURCES => Box::new(send_resources::Handler),
        _ => return None,
    })
}
