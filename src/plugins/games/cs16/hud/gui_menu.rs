use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::config::Team;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// ShowVGUIMenu prefixes the ShowMenu payload with the menu number.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    menu: u8,
    keys: u16,
    seconds: i8,
    more: u8,
    text: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    // Stock HLDS sends a single space as the VGUI caption. Unlike
    // ShowMenu, the class selector is identified by its number.
    match msg.menu {
        2 => game.joining.team_menu(msg.keys, msg.more, &mut s.response),
        26 => game
            .joining
            .class_menu(Team::T, msg.keys, msg.more, &mut s.response),
        27 => game
            .joining
            .class_menu(Team::Ct, msg.keys, msg.more, &mut s.response),
        _ => {}
    }
    Ok(serde_json::to_value(msg)?)
});
