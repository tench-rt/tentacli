use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::frame;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Player slot that owns this attribute snapshot.
    player: u8,
    // Strength, dexterity, constitution, intelligence, perception and charisma in wire order.
    // See Attribute below for how negative modifiers are encoded.
    str: Attribute,
    dex: Attribute,
    con: Attribute,
    int: Attribute,
    per: Attribute,
    chr: Attribute,
    // Experience progress for the current character level.
    experience: u8,
    level: u8,
    // Current and maximum hit points, followed by current and maximum magic points.
    hp: i16,
    max_hp: i16,
    mp: i16,
    max_mp: i16,
}

// Only -7..-1 denote penalties in net.cpp's ATTR handler. Bytes 0x80..0xf8
// represent high positive attributes despite the signed field.
#[derive(BinRead, FieldsMetadata)]
struct Attribute(i8);

impl Serialize for Attribute {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 <= -8 {
            serializer.serialize_u8(self.0 as u8)
        } else {
            serializer.serialize_i8(self.0)
        }
    }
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
