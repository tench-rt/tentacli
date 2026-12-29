use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::config::Team;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// The key mask selects available options. -1 leaves the menu open indefinitely.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    keys: u16,
    seconds: i8,
    more: u8,
    text: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    match msg.text.string().as_str() {
        "#Team_Select" | "#Team_Select_Spect" => {
            game.joining.team_menu(msg.keys, msg.more, &mut s.response)
        }
        "#Terrorist_Select" => {
            game.joining
                .class_menu(Team::T, msg.keys, msg.more, &mut s.response)
        }
        "#CT_Select" => game
            .joining
            .class_menu(Team::Ct, msg.keys, msg.more, &mut s.response),
        _ => {}
    }
    Ok(serde_json::to_value(msg)?)
});
