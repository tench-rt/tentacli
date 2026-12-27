//! TEN payloads for game connections that opt into recording and replay.

pub mod ten;

use anyhow::{Result, ensure};
use std::sync::Arc;

use crate::client::{
    NetworkPlugin, Packet, PacketOpcode, PacketType, PluginLoader, SessionProfile,
};

pub const BEGIN: u8 = 1;
pub const INCOMING: u8 = 2;
pub const OUTGOING: u8 = 3;
pub const END: u8 = 4;

const EXPANDED: u8 = 1;
const READER_FIELDS: u8 = 2;

pub(crate) fn networks() -> impl Iterator<Item = (Arc<dyn NetworkPlugin>, SessionProfile)> {
    inventory::iter::<PluginLoader<dyn NetworkPlugin>>
        .into_iter()
        .filter_map(|loader| {
            let network = (loader.load)();
            let profile = network.session_profile()?;
            Some((network, profile))
        })
}

/// The body is the processor input, before any destructive decode. Include the
/// reader's name and framing size for unknown opcodes and third-party plugins.
pub fn incoming(packet: &Packet) -> Result<(Vec<u8>, usize)> {
    let meta = &packet.metadata;
    let mut bytes = Vec::with_capacity(16 + meta.packet_name.len() + packet.content.body.len());
    let mut push = |kind, value: &[u8]| -> Result<()> {
        bytes.push(kind);
        if kind >= 5 {
            bytes.extend(u16::try_from(value.len())?.to_le_bytes());
        }
        bytes.extend(value);
        Ok(())
    };
    match &meta.opcode {
        PacketOpcode::None => push(0, &[])?,
        PacketOpcode::U8(v) => push(1, &[*v])?,
        PacketOpcode::U16(v) => push(2, &v.to_le_bytes())?,
        PacketOpcode::U32(v) => push(3, &v.to_le_bytes())?,
        PacketOpcode::U64(v) => push(4, &v.to_le_bytes())?,
        PacketOpcode::Text(v) => push(5, v.as_bytes())?,
        PacketOpcode::Raw(v) => push(6, v)?,
    }
    // Some readers expose fields even if no handler recognizes the opcode.
    // Keep these original annotations separate from later processor output.
    let mut flags = if meta.decompressed { EXPANDED } else { 0 };
    if !packet.content.json.is_empty()
        || !meta.offsets_info.is_empty()
        || !meta.bit_ranges.is_empty()
        || meta.msb_first
    {
        flags |= READER_FIELDS;
    }
    bytes.push(flags);
    bytes.extend(u32::try_from(meta.packet_size)?.to_le_bytes());
    bytes.extend(u16::try_from(meta.packet_name.len())?.to_le_bytes());
    bytes.extend(meta.packet_name.as_bytes());
    if flags & READER_FIELDS != 0 {
        let fields = serde_json::to_vec(&(
            &packet.content.json,
            &meta.offsets_info,
            &meta.bit_ranges,
            meta.msb_first,
        ))?;
        bytes.extend(u32::try_from(fields.len())?.to_le_bytes());
        bytes.extend(fields);
    }
    let offset = bytes.len();
    bytes.extend(&packet.content.body);
    Ok((bytes, offset))
}

pub fn decode_incoming(mut bytes: &[u8]) -> Result<Packet> {
    use byteorder::{LittleEndian as LE, ReadBytesExt};
    fn field<'a>(input: &mut &'a [u8]) -> Result<&'a [u8]> {
        let n = input.read_u16::<LE>()? as usize;
        let (data, rest) = input
            .split_at_checked(n)
            .ok_or_else(|| anyhow::anyhow!("Truncated TEN field"))?;
        *input = rest;
        Ok(data)
    }
    let opcode = match bytes.read_u8()? {
        0 => PacketOpcode::None,
        1 => bytes.read_u8()?.into(),
        2 => bytes.read_u16::<LE>()?.into(),
        3 => bytes.read_u32::<LE>()?.into(),
        4 => bytes.read_u64::<LE>()?.into(),
        5 => std::str::from_utf8(field(&mut bytes)?)?.into(),
        6 => field(&mut bytes)?.to_vec().into(),
        _ => anyhow::bail!("Unknown TEN opcode encoding"),
    };
    let mut packet = Packet::default();
    packet.set_opcode(opcode);
    let flags = bytes.read_u8()?;
    ensure!(
        flags & !(EXPANDED | READER_FIELDS) == 0,
        "Invalid TEN packet flags"
    );
    packet.metadata.decompressed = flags & EXPANDED != 0;
    packet.set_packet_size(bytes.read_u32::<LE>()? as usize);
    packet.set_packet_name(std::str::from_utf8(field(&mut bytes)?)?.into());
    if flags & READER_FIELDS != 0 {
        let n = bytes.read_u32::<LE>()? as usize;
        let (fields, body) = bytes
            .split_at_checked(n)
            .ok_or_else(|| anyhow::anyhow!("Truncated TEN reader fields"))?;
        (
            packet.content.json,
            packet.metadata.offsets_info,
            packet.metadata.bit_ranges,
            packet.metadata.msb_first,
        ) = serde_json::from_slice(fields)?;
        bytes = body;
    }
    packet.set_body(bytes.to_vec());
    Ok(packet)
}

/// Outgoing data is for inspection only. Never persist the serializer's private wire copy.
pub fn outgoing(packet: &Packet) -> Result<Vec<u8>> {
    ensure!(
        packet.metadata.packet_type == PacketType::Outgoing,
        "Expected an outgoing packet"
    );
    Ok(serde_json::to_vec(packet)?)
}

pub fn decode_outgoing(bytes: &[u8]) -> Result<Packet> {
    let packet: Packet = serde_json::from_slice(bytes)?;
    ensure!(
        packet.metadata.packet_type == PacketType::Outgoing,
        "Invalid outgoing TEN record"
    );
    Ok(packet)
}
