mod add_script;
mod attach_script;
mod change_elevation;
mod delete_static;
mod edit_hue_data;
mod edit_npc_data;
mod edit_npc_speech;
mod edit_object;
mod edit_script;
mod edit_template_data;
mod edit_tile_data;
mod god_view_data;
mod god_view_query;
mod load_area;
mod load_area_request;
mod move_character;
mod move_object;
mod move_static;
mod new_region;
mod remove_from_group;
mod script_names;
mod server_list_add;
mod server_list_remove;
mod server_listing;
mod simped;
mod target_object_list;
mod trigger_edit;
mod update_regions;

use super::processors::Inspect;
use crate::client::prelude::*;
use crate::plugins::games::uo::opcodes::Opcode;

pub(super) struct EditorProcessor;

impl Processor for EditorProcessor {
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
        Opcode::EDIT_OBJECT => Box::new(edit_object::Handler),
        Opcode::EDIT_TILE_DATA => Box::new(edit_tile_data::Handler),
        Opcode::EDIT_NPC_DATA => Box::new(edit_npc_data::Handler),
        Opcode::EDIT_TEMPLATE_DATA => Box::new(edit_template_data::Handler),
        Opcode::EDIT_HUE_DATA => Box::new(edit_hue_data::Handler),
        Opcode::CHANGE_ELEVATION => Box::new(change_elevation::Handler),
        Opcode::ADD_SCRIPT => Box::new(add_script::Handler),
        Opcode::EDIT_NPC_SPEECH => Box::new(edit_npc_speech::Handler),
        Opcode::MOVE_OBJECT => Box::new(move_object::Handler),
        Opcode::REMOVE_FROM_GROUP => Box::new(remove_from_group::Handler),
        Opcode::SCRIPT_NAMES => Box::new(script_names::Handler),
        Opcode::EDIT_SCRIPT => Box::new(edit_script::Handler),
        Opcode::UPDATE_REGIONS => Box::new(update_regions::Handler),
        Opcode::NEW_REGION => Box::new(new_region::Handler),
        Opcode::SERVER_LISTING => Box::new(server_listing::Handler),
        Opcode::SERVER_LIST_ADD => Box::new(server_list_add::Handler),
        Opcode::SERVER_LIST_REMOVE => Box::new(server_list_remove::Handler),
        Opcode::DELETE_STATIC => Box::new(delete_static::Handler),
        Opcode::MOVE_STATIC => Box::new(move_static::Handler),
        Opcode::LOAD_AREA => Box::new(load_area::Handler),
        Opcode::LOAD_AREA_REQUEST => Box::new(load_area_request::Handler),
        Opcode::SIMPED => Box::new(simped::Handler),
        Opcode::ATTACH_SCRIPT => Box::new(attach_script::Handler),
        Opcode::GOD_VIEW_QUERY => Box::new(god_view_query::Handler),
        Opcode::GOD_VIEW_DATA => Box::new(god_view_data::Handler),
        Opcode::MOVE_CHARACTER => Box::new(move_character::Handler),
        Opcode::TRIGGER_EDIT => Box::new(trigger_edit::Handler),
        Opcode::TARGET_OBJECT_LIST => Box::new(target_object_list::Handler),
        _ => return None,
    })
}
