use anyhow::{Result, ensure};
use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use super::types::Registration;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Text;
use crate::plugins::games::mindustry::network::Live;
use crate::plugins::games::mindustry::opcodes::Opcode;

// NetServer tracks identity changes per address. Keep the observer's own
// identity stable across launches, independently of any installed player.
pub struct Identity([u8; 16]);

impl Identity {
    pub fn load(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(path) {
            Ok(mut file) => {
                let bytes: [u8; 16] = rand::random();
                file.write_all(&bytes)?;
                Ok(Self(bytes))
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let bytes = std::fs::read(path)?;
                Ok(Self(bytes.try_into().map_err(|_| {
                    anyhow::anyhow!("Invalid Mindustry identity file")
                })?))
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn login(&self, name: &str) -> Result<Packet> {
        let uuid = u64::from_be_bytes(self.0[..8].try_into()?);
        let usid = format!("{:016x}", u64::from_be_bytes(self.0[8..].try_into()?));
        let mut packet = Connect {
            // Version.init separates the build (160) from the revision (.9).
            build: 160,
            version_type: "official".into(),
            name: name.into(),
            locale: "en".into(),
            usid: usid.as_str().into(),
            uuid,
            checksum: u64::from(crc32fast::hash(&uuid.to_be_bytes())),
            mobile: 0,
            color: 0x61d8ffff,
            mods: 0,
        }
        .pack()?;
        // Never publish identity bytes to TUI, loggers or exported recordings.
        // The send queue owns the unredacted buffer until serialization.
        let encoded = packet.content.body.clone();
        let mut fields: serde_json::Value = serde_json::from_str(&packet.content.json)?;
        for key in ["usid", "uuid", "checksum"] {
            let range = &packet.metadata.offsets_info[key];
            packet.content.body[range.offset..range.offset + range.size].fill(0);
            fields[key] = "[private]".into();
        }
        packet.set_json(serialize_packet_json(&fields)?);
        packet.set_encoded_body(encoded);
        Ok(packet)
    }
}

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(CONNECT_PACKET)]
#[opcode(U8(Opcode::CONNECT_PACKET))]
#[bw(big)]
struct Connect {
    // Version.build is the integer 160 even when the displayed revision is 160.9.
    build: i32,
    // Release channel string such as "official", checked separately from the build.
    version_type: Text,
    // Player name visible in the lobby and in subsequent player state.
    name: Text,
    // Client language tag used for localized server messages.
    locale: Text,
    // Opaque client identifier sent as text. Treat this and the following identity fields as
    // private.
    usid: Text,
    // Packets.ConnectPacket writes the eight UUID bytes then CRC32 as a Java long.
    uuid: u64,
    // CRC32 of the eight UUID bytes, widened to the eight-byte field used in
    // ConnectPacket.write.
    checksum: u64,
    // Platform flag, 0 for desktop and 1 for mobile.
    mobile: u8,
    // Player tint packed as RGBA8888.
    color: u32,
    // Number of mod name strings that follow. The observer advertises an empty list.
    mods: u8,
}

pub(super) struct Handler;

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        // Server.update sends a new RegisterUDP on TCP. Its ID is zero, not
        // the connection ID used in the client's outgoing UDP datagram.
        Registration::unpack(packet)?;
        let mut ctx = context.write().await;
        let Some(live) = ctx.get_mut::<Live>() else {
            return Ok(vec![]);
        };
        ensure!(
            live.registration.take().is_some(),
            "Unexpected UDP confirmation"
        );
        let login = live
            .login
            .take()
            .ok_or_else(|| anyhow::anyhow!("Duplicate login"))?;
        Ok(vec![HandlerOutput::Packets(vec![login])])
    }
}
