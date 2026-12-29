use async_trait::async_trait;
use binrw::{BinRead, BinWrite};
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::config::Connection;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::objects::{self, Key};
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinRead, BinWrite, Serialize, FieldsMetadata)]
#[br(little)]
struct SyncPlayer {
    // In PC 329 SyncPlayer, voice and pitch precede the hair ID.
    // The player slot is local to this connection, not a platform identity.
    player_slot: u8,
    skin: u8,
    voice: u8,
    pitch: f32,
    hair: u8,
    name: Text,
    hair_dye: u8,
    // Each set bit hides the corresponding equipped accessory or misc slot.
    hidden_accessories: u16,
    hidden_misc: u8,
    // RGB triples in character creation order.
    hair_color: [u8; 3],
    skin_color: [u8; 3],
    eye_color: [u8; 3],
    shirt_color: [u8; 3],
    undershirt_color: [u8; 3],
    pants_color: [u8; 3],
    shoe_color: [u8; 3],
    // Bits 0/1/3 select Mediumcore/Hardcore/Journey. Bit 2 unlocks the extra slot.
    difficulty: u8,
    // Biome torch settings (0..2) and super cart unlock/activation (3..4).
    unlocks: u8,
    // Permanent consumables, from Aegis Crystal (bit 0) to Artisan Loaf (bit 6).
    upgrades: u8,
}

pub(crate) fn identity(slot: u8, config: &Connection) -> anyhow::Result<Packet> {
    Outgoing(SyncPlayer {
        player_slot: slot,
        skin: 0,
        voice: 0,
        pitch: 0.0,
        hair: 0,
        name: Text(config.name.clone()),
        hair_dye: 0,
        hidden_accessories: 0,
        hidden_misc: 0,
        hair_color: [92, 63, 45],
        skin_color: [234, 178, 137],
        eye_color: [47, 76, 80],
        shirt_color: [40, 100, 120],
        undershirt_color: [210, 221, 193],
        pants_color: [72, 81, 103],
        shoe_color: [45, 37, 43],
        difficulty: if config.journey { 8 } else { 0 },
        unlocks: 0,
        upgrades: 0,
    })
    .pack()
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(SYNC_PLAYER)]
#[opcode(U8(Opcode::SYNC_PLAYER))]
#[bw(little)]
struct Outgoing(SyncPlayer);

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = SyncPlayer::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            world.update(Key::Player(incoming.player_slot), row);
        })
        .await
    }
}
