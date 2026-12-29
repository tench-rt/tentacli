mod copy_to_clipboard;
mod create_marker;
mod follow_up_menu;
mod hide_follow_up_menu;
mod hide_hud_text;
mod hide_menu_builder;
mod info_popup;
mod info_popup_2;
mod info_toast;
mod label;
mod label_2;
mod label_3;
mod menu;
mod menu_builder;
mod menu_builder_choose;
mod menu_builder_update;
mod menu_choose;
mod open_uri;
mod remove_marker;
mod remove_world_label;
mod set_hud_text;
mod text_input;
mod text_input_2;
mod text_input_result;
mod types;
mod update_marker;
mod update_marker_text;
mod update_marker_texture;
mod warning_toast;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

pub(super) struct NoticeProcessor;

impl Processor for NoticeProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(match opcode {
            PacketOpcode::U8(Opcode::SET_HUD_TEXT)
            | PacketOpcode::U8(Opcode::SET_HUD_TEXT_RELIABLE) => {
                vec![Box::new(set_hud_text::Handler)]
            }
            PacketOpcode::U8(Opcode::COPY_TO_CLIPBOARD) => {
                vec![Box::new(copy_to_clipboard::Handler)]
            }
            PacketOpcode::U8(Opcode::OPEN_URI) => vec![Box::new(open_uri::Handler)],
            PacketOpcode::U8(Opcode::INFO_TOAST) => vec![Box::new(info_toast::Handler)],
            PacketOpcode::U8(Opcode::WARNING_TOAST) => vec![Box::new(warning_toast::Handler)],
            PacketOpcode::U8(Opcode::INFO_POPUP)
            | PacketOpcode::U8(Opcode::INFO_POPUP_RELIABLE) => vec![Box::new(info_popup::Handler)],
            PacketOpcode::U8(Opcode::INFO_POPUP_2)
            | PacketOpcode::U8(Opcode::INFO_POPUP_RELIABLE_2) => {
                vec![Box::new(info_popup_2::Handler)]
            }
            PacketOpcode::U8(Opcode::LABEL) | PacketOpcode::U8(Opcode::LABEL_RELIABLE) => {
                vec![Box::new(label::Handler)]
            }
            PacketOpcode::U8(Opcode::LABEL_2) | PacketOpcode::U8(Opcode::LABEL_RELIABLE_2) => {
                vec![Box::new(label_2::Handler)]
            }
            PacketOpcode::U8(Opcode::LABEL_3) | PacketOpcode::U8(Opcode::LABEL_RELIABLE_3) => {
                vec![Box::new(label_3::Handler)]
            }
            PacketOpcode::U8(Opcode::REMOVE_WORLD_LABEL) => {
                vec![Box::new(remove_world_label::Handler)]
            }
            PacketOpcode::U8(Opcode::MENU) => vec![Box::new(menu::Handler)],
            PacketOpcode::U8(Opcode::FOLLOW_UP_MENU) => vec![Box::new(follow_up_menu::Handler)],
            PacketOpcode::U8(Opcode::HIDE_FOLLOW_UP_MENU) => {
                vec![Box::new(hide_follow_up_menu::Handler)]
            }
            PacketOpcode::U8(Opcode::HIDE_MENU_BUILDER) => {
                vec![Box::new(hide_menu_builder::Handler)]
            }
            PacketOpcode::U8(Opcode::MENU_CHOOSE) => vec![Box::new(menu_choose::Handler)],
            PacketOpcode::U8(Opcode::MENU_BUILDER) => vec![Box::new(menu_builder::Handler)],
            PacketOpcode::U8(Opcode::MENU_BUILDER_UPDATE) => {
                vec![Box::new(menu_builder_update::Handler)]
            }
            PacketOpcode::U8(Opcode::MENU_BUILDER_CHOOSE) => {
                vec![Box::new(menu_builder_choose::Handler)]
            }
            PacketOpcode::U8(Opcode::TEXT_INPUT) => vec![Box::new(text_input::Handler)],
            PacketOpcode::U8(Opcode::TEXT_INPUT_2) => vec![Box::new(text_input_2::Handler)],
            PacketOpcode::U8(Opcode::TEXT_INPUT_RESULT) => {
                vec![Box::new(text_input_result::Handler)]
            }
            PacketOpcode::U8(Opcode::CREATE_MARKER) => vec![Box::new(create_marker::Handler)],
            PacketOpcode::U8(Opcode::REMOVE_MARKER) => vec![Box::new(remove_marker::Handler)],
            PacketOpcode::U8(Opcode::UPDATE_MARKER_TEXTURE) => {
                vec![Box::new(update_marker_texture::Handler)]
            }
            PacketOpcode::U8(Opcode::UPDATE_MARKER) => vec![Box::new(update_marker::Handler)],
            PacketOpcode::U8(Opcode::UPDATE_MARKER_TEXT) => {
                vec![Box::new(update_marker_text::Handler)]
            }
            PacketOpcode::U8(Opcode::HIDE_HUD_TEXT) => vec![Box::new(hide_hud_text::Handler)],
            _ => vec![],
        })
    }
}
