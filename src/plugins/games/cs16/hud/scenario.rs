use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// SendHostageIcons and AnnounceFlashInterval share the Scenario
// message. A zero clears the icon. The bomb sprite additionally carries
// two signed shorts for its flash timing in the server's HUD units.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    active: u8,
    #[br(if(active!=0))]
    sprite: Option<Text>,
    #[br(if(active!=0))]
    alpha: Option<u8>,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let mut row = serde_json::to_value(&msg)?;
    if msg.active != 0 && d.remaining() >= 4 {
        row["flash_interval"] = json!(d.number("flash_interval", 16)? as i16);
        row["flash_offset"] = json!(d.number("flash_offset", 16)? as i16);
    }
    if row["sprite"] == "bombticking" {
        super::super::rounds::bomb(s, game, &mut row, "planted");
    }
    Ok(row)
});
