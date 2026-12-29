use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

// SV_FullClientUpdate sends a zero-based slot and a server-assigned
// connection ID. CS player IDs are one-based entity numbers. An empty
// userinfo string releases the slot. The last 16 bytes are opaque.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    slot: u8,
    user_id: u32,
    userinfo: Text,
    identity: [u8; 16],
}

command_handler!(|d, s| {
    let msg = d.read::<Incoming>()?;
    let id = u16::from(msg.slot) + 1;
    ensure!(s.player(id), "Invalid GoldSrc player slot {}", msg.slot);
    let info = msg.userinfo.string();
    let mut parts = info.trim_start_matches('\\').split('\\');
    let mut player = super::super::state::Player {
        user_id: msg.user_id,
        ..Default::default()
    };
    while let (Some(key), Some(value)) = (parts.next(), parts.next()) {
        match key {
            "name" => player.name = value.trim().into(),
            "model" => player.model = value.into(),
            "*hltv" => player.proxy = value == "1",
            _ => {}
        }
    }
    let mut row = serde_json::to_value(&msg)?;
    row["player_id"] = json!(id);
    if info.is_empty() {
        s.identify(id, &mut row);
        row["left"] = json!(true);
        row["name"] = json!(s.name(id));
        std::sync::Arc::make_mut(&mut s.players).remove(&id);
        if std::sync::Arc::make_mut(&mut s.vacant).insert(id) {
            s.retire(id);
        } else {
            row["unchanged"] = json!(true);
        }
    } else {
        let old = s.players.get(&id);
        let replaced = old.is_some_and(|old| old.user_id != msg.user_id);
        let reused = std::sync::Arc::make_mut(&mut s.vacant).remove(&id);
        player.awaiting_entity = old.is_some_and(|p| p.awaiting_entity)
            || ((replaced || reused)
                && s.frames
                    .back()
                    .is_some_and(|f| f.entities.contains_key(&id)));
        row["joined"] = json!(old.is_none() || replaced);
        if replaced {
            row["previous_object_id"] = json!(s.id(id));
            row["previous_kind"] = json!("Player");
            row["previous_name"] = json!(s.name(id));
            s.retire(id);
        }
        if replaced || reused {
            row["reused"] = json!(true);
        }
        s.identify(id, &mut row);
        row["proxy"] = json!(player.proxy);
        row["unnamed"] = json!(player.name.is_empty());
        std::sync::Arc::make_mut(&mut s.players).insert(id, player);
        row["name"] = json!(s.name(id));
    }
    Ok(row)
});
