use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// CHalfLifeMultiplay::DeathNotice sends one-based player indexes.
// Killer 0 is the world. The optional ReGameDLL extension has bits for
// death coordinates (1/8 unit), assisting player and kill rarity.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    killer: u8,
    victim: u8,
    headshot: u8,
    weapon: Text,
}

command_handler!(|d, s, game| {
    let msg = d.read::<Incoming>()?;
    let victim = u16::from(msg.victim);
    let killer = u16::from(msg.killer);
    ensure!(
        s.player(victim) && (killer == 0 || s.player(killer)),
        "Invalid DeathMsg slots"
    );
    let mut row = serde_json::to_value(&msg)?;
    row["victim_object_id"] = json!(s.id(victim));
    row["victim_kind"] = json!("Player");
    row["victim_name"] = json!(s.name(victim));
    if killer != 0 {
        row["killer_object_id"] = json!(s.id(killer));
        row["killer_kind"] = json!("Player");
        row["killer_name"] = json!(s.name(killer));
        if let Some(team) = game.stats.get(&killer).and_then(|p| p.team_id(s)) {
            row["killer_team_object_id"] = json!(team);
            row["killer_team_kind"] = json!("Team");
        }
    }
    if d.remaining() >= 4 {
        let flags = d.number("extensions", 32)?;
        row["extensions"] = json!(flags);
        if flags & 1 != 0 {
            let mut xyz = [0f32; 3];
            for (i, c) in xyz.iter_mut().enumerate() {
                *c = f32::from(d.number(&format!("position/{i}"), 16)? as i16) / 8.0;
            }
            row["position"] = json!(xyz);
        }
        if flags & 2 != 0 {
            let id = d.number("assistant", 8)? as u16;
            row["assistant"] = json!(id);
            if s.player(id) {
                row["assistant_object_id"] = json!(s.id(id));
                row["assistant_kind"] = json!("Player");
                row["assistant_name"] = json!(s.name(id));
            }
        }
        if flags & 4 != 0 {
            row["rarity"] = json!(d.number("rarity", 32)?);
        }
    }
    let stats = game.stats.entry(victim).or_default();
    if let Some(team) = stats.team_id(s) {
        row["victim_team_object_id"] = json!(team);
        row["victim_team_kind"] = json!("Team");
    }
    // Zombie Plague 4 (zombie_plague40.sma, SendDeathMsg) announces
    // infection through the kill feed with the headshot byte set. Leave
    // life and HP to ScoreAttrib and HLTV. Retain the wire fields above.
    if msg.weapon.string().eq_ignore_ascii_case("infection") {
        row["infection"] = json!(true);
    } else {
        stats.dead = Some(true);
        stats.health = Some(0);
    }
    Ok(row)
});
