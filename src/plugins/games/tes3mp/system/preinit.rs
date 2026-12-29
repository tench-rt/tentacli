use anyhow::{Result, ensure};
use async_trait::async_trait;
use binrw::BinRead;
use byteorder::{BigEndian as BE, ReadBytesExt};
use serde::Serialize;

use super::super::{network::Live, opcodes::Opcode};
use crate::client::{SharedContext, prelude::*};

// PacketPreInit sends the manifest in two passes. CrabNet reverses
// the entire NAS { hashN, strSize } struct, so strSize is first on wire.
pub(in crate::plugins::games::tes3mp) fn manifest(content: &[(String, u32)]) -> Result<Vec<u8>> {
    let mut bytes = vec![Opcode::ID_GAME_PREINIT];
    bytes.extend(u64::MAX.to_be_bytes()); // Unassigned GUID before the handshake.
    bytes.extend(u32::try_from(content.len())?.to_be_bytes());
    for (name, _) in content {
        bytes.extend(u32::try_from(name.len())?.to_be_bytes());
        bytes.extend(1u32.to_be_bytes()); // One CRC per installed file.
    }
    for (name, crc) in content {
        bytes.extend(u16::try_from(name.len())?.to_be_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend(crc.to_be_bytes());
    }
    Ok(bytes)
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Reply {
    guid: u64,
    // Zero entries means the server accepted the local load order.
    count: u32,
}

fn required(mut input: &[u8], count: u32) -> Result<Vec<String>> {
    ensure!(count <= 1000, "Invalid TES3MP manifest");
    let mut sizes = Vec::new();
    for _ in 0..count {
        let n = input.read_u32::<BE>()? as usize;
        let hashes = input.read_u32::<BE>()?;
        ensure!(n <= 256 && hashes <= 50, "Invalid TES3MP plugin entry");
        sizes.push((n, hashes));
    }
    let mut names = Vec::new();
    for (n, hashes) in sizes {
        ensure!(
            usize::from(input.read_u16::<BE>()?) == n && input.len() >= n,
            "Invalid TES3MP plugin name"
        );
        names.push(String::from_utf8_lossy(&input[..n]).into_owned());
        input = &input[n..];
        for _ in 0..hashes {
            input.read_u32::<BE>()?;
        }
    }
    ensure!(input.is_empty(), "Trailing TES3MP manifest data");
    Ok(names)
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        let reply = Reply::unpack(packet)?;
        let names = required(&packet.content.body[12..], reply.count)?;
        if reply.count != 0 {
            let mut fields = serde_json::to_value(&reply)?;
            fields["required_content"] = serde_json::json!(names);
            packet.set_json(fields.to_string());
            return Ok(vec![
                HandlerOutput::Messages(vec![Message {
                    msg_type: MsgType::Error,
                    text: format!(
                        "TES3MP rejected content files. Check names, order and CRC32 for {}",
                        names.join(", ")
                    ),
                }]),
                HandlerOutput::Requests(vec![Request::Disconnect(Opcode::ID_GAME_PREINIT.into())]),
            ]);
        }
        if let Some(live) = ctx.write().await.get_mut::<Live>() {
            live.accepted = true;
        }
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preinit_matches_the_two_pass_layout() -> Result<()> {
        let files = vec![
            ("base.esm".to_string(), 0x12345678),
            ("a.esp".to_string(), 7),
        ];
        let bytes = manifest(&files)?;
        assert_eq!(&bytes[..9], &[220, 255, 255, 255, 255, 255, 255, 255, 255]);
        assert_eq!(&bytes[13..21], &[0, 0, 0, 8, 0, 0, 0, 1]);
        assert_eq!(required(&bytes[13..], 2)?, ["base.esm", "a.esp"]);
        assert!(required(&bytes[13..bytes.len() - 1], 2).is_err());
        assert!(required(&[], u32::MAX).is_err());
        Ok(())
    }
}
