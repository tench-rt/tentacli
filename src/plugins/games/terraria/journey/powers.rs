use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::objects::{self, Key};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // CreativePowerManager.Initialize registers IDs in this order. Shared
    // buttons (1..4) have no body, toggles use a byte, sliders a float.
    power: u16,
    #[br(if(matches!(power, 0 | 9 | 10 | 13)))]
    enabled: Option<u8>,
    #[br(if(matches!(power, 5 | 11)))]
    scope: Option<u8>,
    // Per-player toggles send either 255 packed booleans or one slot and state.
    #[br(if(scope == Some(0)))]
    players: Option<[u8; 32]>,
    #[br(if(scope == Some(1) || power == 14))]
    player_slot: Option<u8>,
    #[br(if(scope == Some(1)))]
    player_enabled: Option<u8>,
    #[br(if(matches!(power,6..=8 | 12 | 14)))]
    slider: Option<f32>,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let incoming = Incoming::unpack(packet)?;
        objects::record(packet, context, |world, row| {
            row["opcode_meaning"] = [
                "Freeze time",
                "Dawn",
                "Noon",
                "Dusk",
                "Midnight",
                "Godmode",
                "Wind",
                "Rain",
                "Time rate",
                "Freeze rain",
                "Freeze wind",
                "Placement range",
                "Difficulty",
                "Freeze biome spread",
                "Spawn rate",
            ]
            .get(usize::from(incoming.power))
            .copied()
            .unwrap_or("Journey power")
            .into();
            if let Some(slot) = incoming.player_slot {
                world.reference(Key::Player(slot), row);
            }
        })
        .await
    }
}
