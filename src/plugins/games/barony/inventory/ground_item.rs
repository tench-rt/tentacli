use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::barony::fields::HexTail;
use crate::plugins::games::barony::frame;

// The host packs ITMU's item attributes into two big-endian words. The
// blessing is a signed byte here and a signed 32-bit value in ITEM.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Ground entity whose item properties the host is revealing.
    uid: u32,
    // Upper half of the first packed word, an index into ItemType.
    item_type: u16,
    // Lower half of the first word. The client copies it to skill[15].
    identified: u16,
    // Condition from 0 (broken) to 4 (excellent).
    status: u8,
    // Blessing level. Negative values mean cursed, zero neutral, positive blessed.
    beatitude: i8,
    // Number of items in this stack.
    count: u8,
    // Only the low byte of the variant fits in this compact format.
    appearance: u8,
    // Bytes beyond the two packed words are kept for version comparisons.
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Outgoing {
    // Requesting player slot. Outbound ITMU asks about a ground UID without sending the item
    // attributes.
    player: u8,
    uid: u32,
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

pub(super) fn inspect(packet: &mut Packet) -> anyhow::Result<()> {
    frame::unpack(packet, Outgoing::unpack)?;
    Ok(())
}
