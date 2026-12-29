use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use anyhow::ensure;
use binrw::BinRead;
use serde::Serialize;

// HLDS SV_SendServerinfo_internal begins a new map generation. The local
// slot is zero-based, unlike the entity numbers in subsequent snapshots.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    protocol: i32,
    generation: i32,
    encoded_map_crc: u32,
    client_dll_md5: [u8; 16],
    max_clients: u8,
    slot: u8,
    deathmatch: u8,
    game_dir: Text,
    hostname: Text,
    level: Text,
    map_cycle: Text,
    // Older servers can append an extra string and its 16-byte digest.
    has_extra: u8,
    #[br(if(has_extra != 0))]
    extra_len: Option<u8>,
    #[br(count=extra_len.unwrap_or(0))]
    extra: Vec<u8>,
    #[br(if(has_extra != 0))]
    extra_digest: Option<[u8; 16]>,
}

command_handler!(|d, s| {
    let info = d.read::<Incoming>()?;
    ensure!(
        info.protocol == 48,
        "Unsupported GoldSrc protocol {}",
        info.protocol
    );
    ensure!(
        info.max_clients > info.slot && info.max_clients <= 32,
        "Invalid GoldSrc player slots"
    );
    s.reset();
    // A fresh generation may arrive without a prior stufftext reconnect.
    s.response.reconnect = true;
    s.generation = info.generation;
    s.max_clients = info.max_clients;
    s.local_slot = u16::from(info.slot) + 1;
    s.level = info.level.string();
    s.map_crc = super::super::munge::map_crc(info.encoded_map_crc, info.slot);
    s.spawn_crc = super::super::munge::spawn_crc(s.map_crc, info.generation);
    s.response.send("sendres");
    let mut row = serde_json::to_value(info)?;
    row["map_crc"] = s.map_crc.into();
    Ok(row)
});
