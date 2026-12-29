use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::catalog;
use crate::plugins::games::terraria::objects::{self, Key};

// PC 329 MessageBuffer case 23. A signed life value is preceded by its
// byte width. Full-health updates omit both, even for a multi-phase boss.
#[derive(BinRead, Serialize)]
#[serde(untagged)]
enum Life {
    #[br(magic = 1u8)]
    Byte(i8),
    #[br(magic = 2u8)]
    Short(i16),
    #[br(magic = 4u8)]
    Int(i32),
}

impl Life {
    fn value(&self) -> i32 {
        match self {
            Self::Byte(n) => i32::from(*n),
            Self::Short(n) => i32::from(*n),
            Self::Int(n) => *n,
        }
    }
}

impl CalculateMetadata for Life {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        ctx.offset += 1;
        match self {
            Self::Byte(n) => n.calculate(ctx),
            Self::Short(n) => n.calculate(ctx),
            Self::Int(n) => n.calculate(ctx),
        }
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    // Generation changes on slot reuse. The position is the type's sync
    // anchor in pixels (not necessarily the sprite's top left). Y grows down.
    npc_slot: u8,
    generation: u8,
    x: f32,
    y: f32,
    // Pixels per simulation tick (normally 60 ticks per second).
    velocity_x: f32,
    velocity_y: f32,
    // Player index, 255 for no target. Larger values can designate other NPCs.
    target: u16,
    // Direction X/Y (0..1), present AI floats (2..5), facing (6), full HP (7).
    flags: u8,
    // Scaled player count (0), statue (1), difficulty (2), new spawn (3), shimmer (4).
    extra_flags: u8,
    #[br(if(flags & 4 != 0))]
    ai_0: Option<f32>,
    #[br(if(flags & 8 != 0))]
    ai_1: Option<f32>,
    #[br(if(flags & 16 != 0))]
    ai_2: Option<f32>,
    #[br(if(flags & 32 != 0))]
    ai_3: Option<f32>,
    // A signed NPCID. Negative IDs are real variants, e.g. -3 is Green Slime.
    npc_type: i16,
    #[br(if(extra_flags & 1 != 0))]
    scaled_for: Option<u8>,
    #[br(if(extra_flags & 4 != 0))]
    difficulty: Option<f32>,
    #[br(if(flags & 128 == 0))]
    life: Option<Life>,
    // NetMessage writes one final release owner only for catchable types.
    // The TCP frame bounds this field independently of the client's bestiary.
    #[br(try)]
    release_owner: Option<u8>,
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
            let key = Key::Npc(incoming.npc_slot);
            if let Some(old) = world.get(key)
                && old["generation"].is_number()
                && old["generation"] != incoming.generation
            {
                world.forget(key);
            }
            let species = catalog::npc(incoming.npc_type);
            row["species"] = species.clone().into();
            row["name"] = if let Some(given) =
                world.get(key).and_then(|npc| npc["given_name"].as_str())
                && !given.is_empty()
            {
                format!("{given} ({species})")
            } else {
                species
            }
            .into();
            row["full_life"] = incoming.life.is_none().into();
            if incoming.life.as_ref().is_some_and(|hp| hp.value() <= 0) {
                world.remove(key, row, false);
            } else {
                if incoming.target < 255 {
                    world.participant(Key::Player(incoming.target as u8), row);
                }
                world.update(key, row);
            }
        })
        .await
    }
}
