use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// ReGameDLL cs_bot_learn.cpp broadcasts navigation generation progress.
// cs_bot.h defines draw (0), start (1) and hide (2). Only draw includes
// a percentage, and hide has no title.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    action: u8,
    #[br(if(action==0))]
    percent: Option<u8>,
    #[br(if(action<=1))]
    title: Option<Text>,
}

command_handler!(Incoming);
