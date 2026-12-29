mod battery;
mod blink;
mod buy_close;
mod camera_policy;
mod crosshair;
mod fade;
mod field_of_view;
mod flashlight;
mod fog;
mod game_mode;
mod game_title;
mod geiger;
mod gui_menu;
mod health;
mod hide;
mod hint;
mod hint_arguments;
mod initialize;
mod logo;
mod menu;
mod navigation_progress;
mod progress;
mod progress_offset;
mod scenario;
mod shadow;
mod shake;
mod spectating;
mod status_icon;
mod status_text;
mod status_value;
mod stop_director;
mod train;
mod view_mode;
mod weather;

use crate::client::prelude::*;
use crate::plugins::games::cs16::opcodes::UserMessage as Opcode;

pub struct HudProcessor;

impl Processor for HudProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let PacketOpcode::Text(code) = opcode else {
            return Ok(vec![]);
        };
        Ok(match code.as_str() {
            Opcode::HEALTH => vec![Box::new(health::Handler)],
            Opcode::HUD_TEXT_PRO => vec![Box::new(hint::Handler)],
            Opcode::HUD_TEXT_ARGS => vec![Box::new(hint_arguments::Handler)],
            Opcode::BOT_PROGRESS => vec![Box::new(navigation_progress::Handler)],
            Opcode::SCENARIO => vec![Box::new(scenario::Handler)],
            Opcode::ADSTOP => vec![Box::new(stop_director::Handler)],
            Opcode::RECEIVE_W => vec![Box::new(weather::Handler)],
            Opcode::FLASH_BAT => vec![Box::new(battery::Handler)],
            Opcode::FLASHLIGHT => vec![Box::new(flashlight::Handler)],
            Opcode::GEIGER => vec![Box::new(geiger::Handler)],
            Opcode::TRAIN => vec![Box::new(train::Handler)],
            Opcode::HIDE_WEAPON => vec![Box::new(hide::Handler)],
            Opcode::SET_FOV => vec![Box::new(field_of_view::Handler)],
            Opcode::CROSSHAIR => vec![Box::new(crosshair::Handler)],
            Opcode::SHOW_MENU => vec![Box::new(menu::Handler)],
            Opcode::VGUIMENU => vec![Box::new(gui_menu::Handler)],
            Opcode::BLINK_ACCT => vec![Box::new(blink::Handler)],
            Opcode::STATUS_VALUE => vec![Box::new(status_value::Handler)],
            Opcode::STATUS_TEXT => vec![Box::new(status_text::Handler)],
            Opcode::STATUS_ICON => vec![Box::new(status_icon::Handler)],
            Opcode::BAR_TIME => vec![Box::new(progress::Handler)],
            Opcode::BAR_TIME2 => vec![Box::new(progress_offset::Handler)],
            Opcode::SCREEN_SHAKE => vec![Box::new(shake::Handler)],
            Opcode::SCREEN_FADE => vec![Box::new(fade::Handler)],
            Opcode::FOG => vec![Box::new(fog::Handler)],
            Opcode::SHADOW_IDX => vec![Box::new(shadow::Handler)],
            Opcode::ALLOW_SPEC => vec![Box::new(spectating::Handler)],
            Opcode::FORCE_CAM => vec![Box::new(camera_policy::Handler)],
            Opcode::GAME_MODE => vec![Box::new(game_mode::Handler)],
            Opcode::GAME_TITLE => vec![Box::new(game_title::Handler)],
            Opcode::LOGO => vec![Box::new(logo::Handler)],
            Opcode::RESET_HUD | Opcode::INIT_HUD => vec![Box::new(initialize::Handler)],
            Opcode::VIEW_MODE => vec![Box::new(view_mode::Handler)],
            Opcode::BUY_CLOSE => vec![Box::new(buy_close::Handler)],
            _ => vec![],
        })
    }
}
