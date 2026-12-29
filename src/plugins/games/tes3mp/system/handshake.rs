use anyhow::{Result, ensure};
use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::{network::Live, opcodes::Opcode, wire::Writer};
use crate::client::{SharedContext, prelude::*};

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Challenge {
    // RequestData addresses this connection by its CrabNet GUID.
    guid: u64,
}

fn header(id: u8, guid: u64) -> Writer {
    let mut out = Writer::default();
    out.push(id.into(), 8);
    out.push(guid, 64);
    out
}

fn handshake(guid: u64, password: &str) -> Writer {
    let mut out = header(Opcode::ID_SYSTEM_HANDSHAKE, guid);
    // The stock client answers before the player name dialog opens.
    out.string("");
    out.string(if password.is_empty() {
        "blankpassword"
    } else {
        password
    });
    out
}

fn identity(guid: u64, name: &str) -> Writer {
    // Networking::processPlayerPacket needs a name before ID_LOADED
    // calls OnPlayerConnect. No movement, stats or input are sent.
    let mut out = header(Opcode::ID_PLAYER_BASEINFO, guid);
    out.string(name);
    for _ in 0..4 {
        out.string("");
    } // Model, race, hair, head.
    out.push(0, 8); // ESM::NPC::mFlags is an unsigned char.
    out.string(""); // Birthsign.
    out.push(0, 1); // Do not reset stats.
    out
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let Challenge { guid } = Challenge::unpack(packet)?;
        ensure!(
            packet.content.body.len() == 8,
            "Malformed TES3MP handshake request"
        );
        let mut ctx = ctx.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        ensure!(
            live.accepted && !live.joined && guid == live.guid,
            "Unexpected TES3MP handshake"
        );
        let password = std::env::var("TES3MP_SERVER_PASSWORD").unwrap_or_default();
        ensure!(
            password.len() <= 256 && !password.contains('\0'),
            "Invalid TES3MP server password length"
        );
        live.link.join(
            handshake(guid, &password),
            identity(guid, &live.name),
            header(Opcode::ID_LOADED, guid),
        )?;
        live.joined = true;
        Ok(vec![HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Info,
            text: "TES3MP 0.8.1 accepted the content files".into(),
        }])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::tes3mp::wire::Bits;

    #[test]
    fn identity_ends_after_one_byte_of_npc_flags_birthsign_and_reset_bit() -> Result<()> {
        let out = identity(42, "Visitor");
        let mut bits = Bits::new(&out.bytes);
        assert_eq!(bits.read(8)?, u64::from(Opcode::ID_PLAYER_BASEINFO));
        assert_eq!(bits.read(64)?, 42);
        assert_eq!(bits.string()?, "Visitor");
        for _ in 0..4 {
            assert!(bits.string()?.is_empty());
        }
        assert_eq!(bits.read(8)?, 0);
        assert!(bits.string()?.is_empty());
        assert_eq!(bits.read(1)?, 0);
        assert_eq!(bits.pos, out.bits);
        Ok(())
    }
}
