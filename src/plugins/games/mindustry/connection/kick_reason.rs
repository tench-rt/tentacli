use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use serde_json::json;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::opcodes::Opcode;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Zero-based Packets.KickReason enum index. In v160.9, 0 means kick, 1 means
    // clientOutdated and 2 means serverOutdated.
    reason: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        // Packets.KickReason ordinal in v160.9.
        let code = Incoming::unpack(packet)?.reason;
        packet.set_json(serialize_packet_json(&json!({
            "reason":code,"opcode_meaning":Opcode::meaning(Opcode::KICK_2)
        }))?);
        let reason = [
            "kick",
            "client outdated",
            "server outdated",
            "banned",
            "game over",
            "recent kick",
            "name in use",
            "ID in use",
            "empty name",
            "custom client",
            "server closed",
            "vote",
            "type mismatch",
            "whitelist",
            "player limit",
            "server restarting",
        ]
        .get(usize::from(code))
        .copied()
        .unwrap_or("unknown");
        Ok(super::types::disconnect(code, reason))
    }
}
