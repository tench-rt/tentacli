use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// ReGameDLL sends player funds in dollars. -1 hides the amount from spectators.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    money: i32,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.player_id);
    ensure!(s.player(id), "Invalid Account slot");
    let stats = game.stats.entry(id).or_default();
    let value = (msg.money >= 0).then_some(msg.money);
    let mut row = serde_json::to_value(&msg)?;
    row["unchanged"] = json!(stats.money == value);
    stats.money = value;
    stats.money_sequence = s.sequence;
    row["hidden"] = json!(value.is_none());
    Ok(row)
});
