use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// CBasePlayer::SetScoreboardAttributes uses bits 0 dead, 1 C4, 2 VIP,
// 3 defuse kit (ReGameDLL). The server may hide an enemy's equipment.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    player_id: u8,
    flags: u8,
}

command_handler!(|d, s, game| {
    use crate::plugins::games::cs16::objects::BOMB;
    let msg = d.read::<Incoming>()?;
    let slot = u16::from(msg.player_id);
    ensure!(s.player(slot), "Invalid ScoreAttrib slot {slot}");
    let stats = game.stats.entry(slot).or_default();
    let mut row = serde_json::to_value(&msg)?;
    let dead = msg.flags & 1 != 0;
    row["unchanged"] = json!(stats.flags == Some(msg.flags) && stats.dead == Some(dead));
    stats.set_dead(s, dead, &mut row);
    stats.flags = Some(msg.flags);
    stats.flags_sequence = s.sequence;
    row["dead"] = json!(stats.dead);
    row["vip"] = json!(msg.flags & 4 != 0);
    row["defuse_kit"] = json!(msg.flags & 8 != 0);
    if msg.flags & 2 != 0 {
        row["bomb_object_id"] = json!(s.id(BOMB));
        row["bomb_kind"] = json!("Objective");
        row["carrier_changed"] =
            json!(!game.bomb.as_ref().is_some_and(|b| b.carrier == Some(slot)));
        game.bomb_status("carried", Some(slot), None);
    } else if game.bomb.as_ref().is_some_and(|b| b.carrier == Some(slot)) {
        // A missing bit alone cannot distinguish a drop from planting.
        game.bomb_status("carrier unconfirmed", None, None);
    }
    Ok(row)
});
