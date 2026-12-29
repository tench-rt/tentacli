use serde::Serialize;

use crate::client::prelude::*;

pub(in crate::plugins::games::openarena) fn field(
    packet: &mut Packet,
    key: &str,
    offset: usize,
    size: usize,
) {
    if size == 0 {
        return;
    }
    packet
        .metadata
        .offsets_info
        .insert(key.into(), MetadataValue { offset, size });
}

// CL_ConnectionlessPacket reads decimal signed words. In protocol 71 the
// server echoes the client nonce and advertises the negotiated protocol.
// A legacy challengeResponse can end immediately after the first word.
#[derive(Serialize)]
pub(super) struct Response {
    // Server-chosen value returned in CONNECT. Decimal spelling can be negative even though
    // the channel stores the same 32 bits as u32.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) challenge: Option<i32>,
    // Echo of our GET_CHALLENGE nonce. It ties this answer to the current attempt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) client_challenge: Option<i32>,
    // Advertised wire version. Protocol 71 requires the echo and this version field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) protocol: Option<i32>,
}

impl Response {
    pub(super) fn read(packet: &mut Packet) -> anyhow::Result<Self> {
        let text = String::from_utf8_lossy(&packet.content.body)
            .trim_end_matches('\0')
            .to_owned();
        let mut words = text.split_ascii_whitespace();
        let mut cursor = 0;
        let mut number = |name| -> anyhow::Result<Option<i32>> {
            let Some(word) = words.next() else {
                return Ok(None);
            };
            let start = cursor + text[cursor..].find(word).unwrap();
            let value = word.parse()?;
            field(packet, name, start, word.len());
            cursor = start + word.len();
            Ok(Some(value))
        };
        let response = Self {
            challenge: number("challenge")?,
            client_challenge: number("client_challenge")?,
            protocol: number("protocol")?,
        };
        packet.set_json(serialize_packet_json(&response)?);
        Ok(response)
    }
}
