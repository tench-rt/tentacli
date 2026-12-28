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
    // As a handler, a fixed layout reads one server payload. Nested records use
    // the cursor form below so every field keeps its offset in the same body.
    ($first:ident: $($fields:tt)+) => {
        |packet, _| $crate::plugins::games::uo::protocol::read(packet, |f, _| {
            $crate::plugins::games::uo::protocol::layout!(f, $first: $($fields)+);
            Ok(())
        })
    };
    ($f:ident, $($name:ident: $method:ident $(($($arg:expr),*))?),+ $(,)?) => {{
        $($f.$method(stringify!($name) $(, $($arg),*)?)?;)+
    }};
}

pub(super) use layout;

mod commands;
pub(super) mod dialogs;
mod fields;
pub(super) mod items;
mod legacy;
pub(super) mod messages;
mod requests;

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
    if outgoing && requests::inspect(f, opcode, config)? {
        return Ok(true);
    }
    match opcode {
        Opcode::FOLLOW => layout!(f, target: u32, follower: u32),
        Opcode::DEATH_STATUS => layout!(f, action: u8),
        Opcode::UNKNOWN_32 => layout!(f, unknown: u8),
        Opcode::MAP_DATA => layout!(f, serial: u32, action: u8, pin: u8, x: u16, y: u16),
        Opcode::TARGET => {
            layout!(
                f,
                kind: u8,
                cursor: u32,
                flags: u8,
                serial: u32,
                x: u16,
                y: u16,
                reserved: u8,
                z: i8,
                graphic: u16
            )
        }
        Opcode::TRADE => items::trade(f)?,
        Opcode::DYE => {
            layout!(f, serial: u32);
            if outgoing {
                layout!(f, graphic: u16, hue: hue);
            } else {
                layout!(f, hue: u16, graphic: u16);
            }
        }
        Opcode::BOOK_DATA => dialogs::book_pages(f)?,
        Opcode::OPEN_BOOK | Opcode::OPEN_BOOK_NEW => dialogs::book(f, opcode)?,
        Opcode::BULLETIN_BOARD => messages::bulletin(f, outgoing)?,
        Opcode::ASCII_PROMPT | Opcode::UNICODE_PROMPT => messages::prompt(f, opcode)?,
        Opcode::CHARACTER_PROFILE => messages::profile(f, outgoing)?,
        Opcode::ACCOUNT_ID => layout!(f, account: u32, value: u32),
        Opcode::ASSIST_VERSION => commands::assist_version(f, outgoing)?,
        Opcode::VIEW_RANGE => layout!(f, range: u8),
        Opcode::TRIP_TIME | Opcode::USER_TRIP_TIME => {
            f.alias("ticks_ms", "ticks");
            layout!(f, sequence: u8, ticks_ms: u32);
        }
        Opcode::CONFIGURATION_FILE => layout!(f, file_type: u8, data: tail),
        Opcode::EXTENDED_COMMAND => commands::extended(f, outgoing)?,
        Opcode::ENCODED_COMMAND => commands::encoded(f)?,
        Opcode::KRRIOS => commands::krrios(f, outgoing)?,
        Opcode::MAHJONG => dialogs::mahjong(f)?,
        // The request's clock source is unspecified. Shards can use different
        // epochs for the three millisecond counters in the response.
        Opcode::TIME_SYNC_REQUEST => layout!(f, client_time: u64),
        Opcode::TIME_SYNC_RESPONSE => {
            f.alias("client_time_ms", "client_time");
            f.alias("server_receive_time_ms", "server_receive_time");
            f.alias("server_send_time_ms", "server_send_time");
            layout!(f, client_time_ms: u64, server_receive_time_ms: u64, server_send_time_ms: u64)
        }
        _ => return legacy::inspect(f, opcode),
    }
    Ok(true)
}
