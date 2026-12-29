mod account_login;
mod ascii_speech;
mod attack_request;
mod bug_report;
mod chat_command;
mod client_metrics;
mod client_type;
mod client_version;
mod crash_report;
mod create_character;
mod create_character_ec;
mod delete_character;
mod disconnect;
mod double_click;
mod drop_item;
mod equip_macro;
mod equip_request;
mod game_login;
mod god_mode_request;
mod gump_response;
mod help_request;
mod lift_item;
mod login_seed;
mod logout_ack;
mod menu_response;
mod mobile_name;
mod mobile_query;
mod move_ack;
mod move_request;
mod object_help_request;
mod object_properties;
mod open_chat;
mod ping;
mod play_character;
mod public_house_content;
mod rename_character;
mod select_server;
mod sell_reply;
mod single_click;
mod skills;
mod system_info;
mod text_command;
mod text_entry_reply;
mod tip_request;
mod unequip_macro;
mod unicode_speech;
mod update_statics;
mod war_mode;

use crate::client::prelude::*;
use crate::plugins::games::uo::{
    config::Config,
    inspection::Inspector,
    opcodes::Opcode,
    protocol::{self, Fields},
};

pub(super) struct RequestProcessor;

impl Processor for RequestProcessor {
    fn inspect_outgoing(&self, packet: &mut Packet, ctx: &CtxMap) -> anyhow::Result<()> {
        let PacketOpcode::U8(opcode) = packet.metadata.opcode else {
            return Ok(());
        };
        if !super::activity::is_request(opcode) {
            return Ok(());
        }
        let config = Config::get(ctx)?;
        // The frame reader sets a size-only JSON object before field decoding.
        if packet.metadata.offsets_info.is_empty() || packet.content.json.is_empty() {
            protocol::inspect(packet, config)?;
        }
        if let Some(inspector) = ctx.get::<Inspector>() {
            inspector.annotate(packet, config)?;
        }
        Ok(())
    }

    fn get_handlers(
        &mut self,
        _: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        Ok(vec![])
    }
}

// The client can assign different fields to a server opcode, e.g. MOVE_ACK.
// This pass runs before trying the bidirectional layouts in each domain.
pub(in crate::plugins::games::uo) fn request_fields(
    f: &mut Fields,
    opcode: u8,
    config: &Config,
) -> anyhow::Result<bool> {
    match opcode {
        Opcode::CREATE_CHARACTER_OLD | Opcode::CREATE_CHARACTER => {
            create_character::inspect(f, opcode)?
        }
        Opcode::DISCONNECT => disconnect::inspect(f)?,
        Opcode::MOVE_REQUEST => move_request::inspect(f)?,
        Opcode::ASCII_SPEECH => ascii_speech::inspect(f, opcode)?,
        Opcode::GOD_MODE_REQUEST => god_mode_request::inspect(f)?,
        Opcode::ATTACK_REQUEST => attack_request::inspect(f)?,
        Opcode::DOUBLE_CLICK => double_click::inspect(f)?,
        Opcode::SINGLE_CLICK => single_click::inspect(f)?,
        Opcode::MOBILE_NAME => mobile_name::inspect(f)?,
        Opcode::LIFT_ITEM => lift_item::inspect(f)?,
        Opcode::DROP_ITEM => drop_item::inspect(f, config)?,
        Opcode::TEXT_COMMAND => text_command::inspect(f)?,
        Opcode::EQUIP_REQUEST => equip_request::inspect(f)?,
        Opcode::MOVE_ACK => move_ack::inspect(f)?,
        Opcode::MOBILE_QUERY => mobile_query::inspect(f)?,
        Opcode::SKILLS => skills::inspect(f)?,
        Opcode::UPDATE_STATICS => update_statics::inspect(f)?,
        Opcode::SELL_REPLY => sell_reply::inspect(f)?,
        Opcode::PLAY_CHARACTER => play_character::inspect(f)?,
        Opcode::WAR_MODE => war_mode::inspect(f)?,
        Opcode::PING => ping::inspect(f)?,
        Opcode::RENAME_CHARACTER => rename_character::inspect(f)?,
        Opcode::MENU_RESPONSE => menu_response::inspect(f)?,
        Opcode::ACCOUNT_LOGIN | Opcode::ACCOUNT_LOGIN_EXTENDED => account_login::inspect(f)?,
        Opcode::DELETE_CHARACTER => delete_character::inspect(f)?,
        Opcode::CREATE_CHARACTER_EC => create_character_ec::inspect(f)?,
        Opcode::GAME_LOGIN => game_login::inspect(f)?,
        Opcode::HELP_REQUEST => help_request::inspect(f)?,
        Opcode::SELECT_SERVER => select_server::inspect(f)?,
        Opcode::SYSTEM_INFO => system_info::inspect(f)?,
        Opcode::TIP_REQUEST => tip_request::inspect(f)?,
        Opcode::TEXT_ENTRY_REPLY => text_entry_reply::inspect(f)?,
        Opcode::UNICODE_SPEECH => unicode_speech::inspect(f)?,
        Opcode::GUMP_RESPONSE => gump_response::inspect(f)?,
        Opcode::CHAT_COMMAND => chat_command::inspect(f)?,
        Opcode::OPEN_CHAT => open_chat::inspect(f)?,
        Opcode::OBJECT_HELP_REQUEST => object_help_request::inspect(f)?,
        Opcode::CLIENT_VERSION => client_version::inspect(f)?,
        Opcode::LOGOUT_ACK => logout_ack::inspect(f)?,
        Opcode::OBJECT_PROPERTIES => object_properties::inspect(f)?,
        Opcode::CLIENT_METRICS => client_metrics::inspect(f)?,
        Opcode::BUG_REPORT => bug_report::inspect(f)?,
        Opcode::CLIENT_TYPE => client_type::inspect(f, config)?,
        Opcode::EQUIP_MACRO => equip_macro::inspect(f)?,
        Opcode::UNEQUIP_MACRO => unequip_macro::inspect(f)?,
        Opcode::LOGIN_SEED => login_seed::inspect(f)?,
        Opcode::CRASH_REPORT => crash_report::inspect(f)?,
        Opcode::OPEN_STORE => {}
        Opcode::PUBLIC_HOUSE_CONTENT => public_house_content::inspect(f)?,
        _ => return Ok(false),
    }
    Ok(true)
}
