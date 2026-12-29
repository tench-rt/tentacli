//! UO packet inspection independent of the login state machine.
//!
//! The frame API takes one uncompressed Classic packet, including its opcode
//! and any length prefix. Neither inspection nor encoding sends network data.
use anyhow::{Result, ensure};
use serde::Serialize;

use crate::client::{Packet, PacketOpcode, PacketType};
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::Inspector;
use crate::plugins::games::uo::opcodes::{Opcode, packet_length};
use crate::plugins::games::uo::{game, login, network};

pub(super) use fields::{Fields, Text};

// Consecutive named fields in wire order. Conditional sections, strings and
// nested records use the same cursor so the TUI can highlight their byte ranges.
macro_rules! layout {
    ($f:ident, $($name:ident: $method:ident $(($($arg:expr),*))?),+ $(,)?) => {{
        $($f.$method(stringify!($name) $(, $($arg),*)?)?;)+
    }};
}

pub(super) use layout;

mod fields;

/// Inspect exactly one packet. The caller supplies the direction because the
/// client and server reuse IDs such as 0x22, 0x3A and 0xD6 for different layouts.
pub fn decode(frame: &[u8], direction: PacketType, config: &Config) -> Result<Packet> {
    let mut packet = network::read_packet(frame, direction, config)?;
    ensure!(
        packet.metadata.packet_size == frame.len(),
        "Expected one complete UO packet"
    );
    if direction == PacketType::Incoming {
        inspect_incoming(&mut packet, config)?;
        Inspector::default().annotate(&mut packet, config)?;
    } else {
        inspect(&mut packet, config)?;
    }
    Ok(packet)
}

pub(super) fn inspect_incoming(packet: &mut Packet, config: &Config) -> Result<()> {
    if !login::inspect(packet)? {
        game::inspect(packet, config)?;
    }
    Ok(())
}

/// Build a client packet from named fields. Variable-length headers are
/// calculated here. Session authentication remains in the login builders.
pub fn encode(opcode: u8, fields: impl Serialize, config: &Config) -> Result<Vec<u8>> {
    let mut writer = Fields::writer(serde_json::to_value(fields)?)?;
    ensure!(
        process(&mut writer, opcode, true, config)?,
        "No client layout for UO packet 0x{opcode:02X}"
    );
    let body = writer.into_bytes()?;
    let size = client_length(opcode, config.game.version);
    ensure!(
        size == 0 || size as usize == body.len() + 1,
        "Invalid UO packet size for 0x{opcode:02X}"
    );
    frame(opcode, size == 0, &body)
}

/// Prepare a client request for `HandlerOutput::Packets` with the same JSON
/// and byte ranges as the inspector. Use the session builders for secrets.
pub fn request(opcode: u8, fields: impl Serialize, config: &Config) -> Result<Packet> {
    let bytes = encode(opcode, fields, config)?;
    let packet = decode(&bytes, PacketType::Outgoing, config)?;
    ensure!(
        bytes.ends_with(&packet.content.body),
        "Cannot send a redacted UO packet through the request builder"
    );
    Ok(packet)
}

pub(super) fn client_length(opcode: u8, version: [u8; 4]) -> u16 {
    // Character creation in newer clients uses 0xF8. ServUO still registers
    // the original 0x00 layout with three skills, regardless of client version.
    match opcode {
        Opcode::CREATE_CHARACTER_OLD => 104,
        Opcode::ACCOUNT_LOGIN_EXTENDED => 0,
        _ => packet_length(opcode, version),
    }
}

pub(super) fn frame(opcode: u8, variable: bool, body: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(body.len() + 3);
    bytes.push(opcode);
    if variable {
        bytes.extend_from_slice(&u16::try_from(body.len() + 3)?.to_be_bytes());
    }
    bytes.extend_from_slice(body);
    Ok(bytes)
}

pub(super) fn inspect(packet: &mut Packet, config: &Config) -> Result<()> {
    let outgoing = packet.metadata.packet_type == PacketType::Outgoing;
    inspect_fields(packet, |f, opcode| process(f, opcode, outgoing, config))
}

pub(super) fn read(
    packet: &mut Packet,
    layout: impl FnOnce(&mut Fields, u8) -> Result<()>,
) -> Result<()> {
    inspect_fields(packet, |f, opcode| {
        layout(f, opcode)?;
        Ok(true)
    })
}

fn inspect_fields(
    packet: &mut Packet,
    layout: impl FnOnce(&mut Fields, u8) -> Result<bool>,
) -> Result<()> {
    let PacketOpcode::U8(opcode) = packet.metadata.opcode else {
        return Ok(());
    };
    let outgoing = packet.metadata.packet_type == PacketType::Outgoing;
    let mut f = Fields::reader(&packet.content.body);
    let handled = match layout(&mut f, opcode) {
        Ok(handled) => handled,
        Err(error) => {
            // A failed handler still produces a hex trace. A truncated packet
            // may not have supplied enough bytes to identify every secret.
            if matches!(
                opcode,
                Opcode::ACCOUNT_LOGIN
                    | Opcode::ACCOUNT_LOGIN_EXTENDED
                    | Opcode::GAME_LOGIN
                    | Opcode::CHANGE_PASSWORD
                    | Opcode::DELETE_CHARACTER
                    | Opcode::KR_ENCRYPTION_RESPONSE
                    | Opcode::CHANGE_CHARACTER
                    | Opcode::CHARACTER_LIST_UPDATE
                    | Opcode::CHAT_COMMAND
            ) {
                packet.content.body.fill(0);
            }
            return Err(error);
        }
    };
    if handled && (outgoing || !packet.content.body.is_empty()) {
        let (json, secrets, expanded) = f.finish(&mut packet.metadata)?;
        if !expanded.is_empty() {
            packet.set_body(expanded);
            packet.metadata.decompressed = true;
        }
        for range in secrets {
            packet.content.body[range].fill(0);
        }
        packet.set_json(json);
    }
    Ok(())
}

fn process(f: &mut Fields, opcode: u8, outgoing: bool, config: &Config) -> Result<bool> {
    if outgoing && game::request_fields(f, opcode, config)? {
        return Ok(true);
    }
    game::shared_fields(f, opcode, outgoing)
}
