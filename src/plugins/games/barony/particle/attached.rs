use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

// The effect sprite describes the particles, never the source entity.
// optional_uid is overloaded (e.g. a duration), so it is not indexed as
// an object reference until the particle type establishes its meaning.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Existing entity that anchors the effect in the world.
    uid: u32,
    // Selects the particle routine and the meaning of the final three words in SPPE.
    particle_type: u8,
    particle_sprite: u16,
    // Some routines look up a second entity here, others read a lifetime at byte 11.
    optional_uid: u32,
    // Lifetime parameter for routines that read their timer at byte 15.
    duration: u32,
    // Final effect-specific argument, preserved as a raw word.
    optional_data: u32,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        frame::unpack(packet, Incoming::unpack)?;
        Ok(vec![])
    }
}
