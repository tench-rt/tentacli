use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// RoundTime is a clock correction in seconds. It may also be sent mid-round.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    seconds: i16,
}

command_handler!(|d, s, game| {
    let clock = d.read::<Incoming>()?;
    game.seconds = Some((clock.seconds, s.sequence));
    Ok(serde_json::to_value(clock)?)
});
