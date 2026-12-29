//! Small protocol-48 messages shared by decoder and terminal tests.
use super::{Cs16Plugin, PLUGIN_LABEL, Processors, opcodes::Service as Op};
use crate::client::SharedContext;
use crate::client::prelude::*;

#[derive(Default)]
pub(crate) struct Bits {
    data: Vec<u8>,
    bit: usize,
}

impl Bits {
    pub fn push(&mut self, value: u32, width: usize) {
        for i in 0..width {
            if self.bit.is_multiple_of(8) {
                self.data.push(0);
            }
            self.data[self.bit / 8] |= (((value >> i) & 1) as u8) << (self.bit % 8);
            self.bit += 1;
        }
    }

    pub fn string(&mut self, value: &str) {
        for byte in value.bytes().chain([0]) {
            self.push(u32::from(byte), 8);
        }
    }

    pub fn finish(self) -> Vec<u8> {
        self.data
    }
}

pub fn server_info(map: &str) -> Vec<u8> {
    let mut body = vec![Op::SVC_SERVERINFO];
    body.extend(48i32.to_le_bytes());
    body.extend(17i32.to_le_bytes()); // Map generation
    body.extend(777u32.to_le_bytes());
    body.extend([0; 16]); // Client DLL digest
    body.extend([16, 15, 1]); // Slots, proxy slot, multiplayer mode
    body.extend(b"cstrike\0Test server\0");
    body.extend(map.as_bytes());
    body.extend([0, 0, 0]); // Map path terminator, empty cycle, no optional digest
    body
}

pub fn register(id: u8, name: &str, size: u8) -> Vec<u8> {
    let mut body = vec![Op::SVC_NEWUSERMSG, id, size];
    body.extend(name.as_bytes());
    body.resize(19, 0);
    body
}

pub fn player(id: u8, name: &str) -> Vec<u8> {
    let mut body = vec![Op::SVC_UPDATEUSERINFO, id - 1];
    body.extend((100 + u32::from(id)).to_le_bytes());
    if !name.is_empty() {
        body.extend(format!("\\name\\{name}\\model\\gign").as_bytes());
    }
    body.push(0);
    body.extend([0; 16]);
    body
}

pub fn description(table: &str, fields: &[(&str, u32, u32, u32)]) -> Vec<u8> {
    let mut command = vec![Op::SVC_DELTADESCRIPTION];
    command.extend(table.as_bytes());
    command.push(0);
    command.extend((fields.len() as u16).to_le_bytes());
    let mut bits = Bits::default();
    for &(name, flags, width, scale) in fields {
        bits.push(1, 3);
        bits.push(0x73, 8); // Type, name, width and both multipliers
        bits.push(flags, 32);
        bits.string(name);
        bits.push(width, 8);
        bits.push(4000 * scale, 32);
        bits.push(4000, 32);
    }
    command.extend(bits.finish());
    command
}

// svc_resourcelist uses an unaligned 12-bit count and model indexes.
// No download, digest, reserved data or consistency requests in this list.
pub fn models(entries: &[(u16, &str)]) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.push(entries.len() as u32, 12);
    for &(id, name) in entries {
        bits.push(2, 4);
        bits.string(name);
        bits.push(u32::from(id), 12);
        bits.push(0, 24 + 3 + 1);
    }
    bits.push(0, 1);
    let mut out = vec![Op::SVC_RESOURCELIST];
    out.extend(bits.finish());
    out
}

pub fn signon() -> Vec<u8> {
    let fields = [("origin[0]", 0x80000004, 16, 8), ("modelindex", 8, 10, 1)];
    [
        server_info("maps/de_dust2.bsp"),
        description("entity_state_player_t", &fields),
        description("entity_state_t", &fields),
        register(91, "TeamInfo", 255),
        register(92, "DeathMsg", 255),
        register(93, "HLTV", 2),
        register(94, "BombDrop", 7),
        register(95, "TeamScore", 255),
    ]
    .concat()
}

// TeamScore is a variable-length message with a NUL-terminated team
// name and its signed 16-bit round score.
pub fn team_score(team: &str, score: i16) -> Vec<u8> {
    let mut msg = vec![95, (team.len() + 3) as u8];
    msg.extend(team.bytes().chain([0]));
    msg.extend(score.to_le_bytes());
    msg
}

// CBasePlayer::Radio sends the sound first, then a location-aware
// caption to the same recipient. The two commands have different keys.
pub fn radio_setup() -> Vec<u8> {
    [
        register(96, "SendAudio", 255),
        register(97, "TextMsg", 255),
        player(7, "Nova"),
    ]
    .concat()
}

pub fn center(token: &str) -> Vec<u8> {
    let mut msg = vec![97, (token.len() + 2) as u8, 4]; // HUD_PRINTCENTER
    msg.extend(token.bytes().chain([0]));
    msg
}

pub fn enemy_spotted(slot: u8) -> Vec<u8> {
    radio_audio(slot, b"%!MRAD_ENEMYSPOT\0")
}

pub fn radio_audio(slot: u8, sentence: &[u8]) -> Vec<u8> {
    let mut body = vec![96, (1 + sentence.len() + 2) as u8, slot];
    body.extend(sentence);
    body.extend(100u16.to_le_bytes()); // Normal pitch
    body
}

pub fn radio_caption(location: bool) -> Vec<u8> {
    let caption: &[u8] = if location {
        b"7\0#Game_radio_location\0Nova\0Yard\0#Enemy_spotted\0"
    } else {
        b"7\0#Game_radio\0Nova\0#Enemy_spotted\0"
    };
    let mut body = vec![97, (caption.len() + 1) as u8, 5];
    body.extend(caption);
    body
}

// Register ScoreInfo at 97 before use. Its legacy class field is zero.
pub fn score_info(slot: u8, team: i16, frags: i16, deaths: i16) -> Vec<u8> {
    let mut msg = vec![97, slot];
    for stat in [frags, deaths, 0, team] {
        msg.extend(stat.to_le_bytes());
    }
    msg
}

pub fn position(bits: &mut Bits, x: i16) {
    // One byte mask, only origin[0], sign first and 15 magnitude bits.
    bits.push(1, 3);
    bits.push(1, 8);
    bits.push(u32::from(x < 0), 1);
    bits.push(u32::from(x.unsigned_abs()) * 8, 15);
}

pub fn full(id: u16, x: i16) -> Vec<u8> {
    snapshot(id, |bits| position(bits, x))
}

pub fn with_model(id: u16, model_index: u16) -> Vec<u8> {
    snapshot(id, |bits| {
        bits.push(1, 3);
        bits.push(2, 8); // Only modelindex in the sign-on table
        bits.push(u32::from(model_index), 10);
    })
}

// Show both sides of one scene. Nova holds a USP, a Glock she dropped
// is still linked to her slot and another Glock has no player link.
pub fn held_and_dropped_weapons() -> Vec<u8> {
    let mut bits = Bits::default();
    for (id, model, owner) in [(7, 9, 0), (17, 10, 7), (18, 10, 0)] {
        bits.push(0, 1);
        bits.push(1, 1);
        bits.push(id, 11);
        bits.push(0, 2);
        bits.push(1, 3);
        bits.push(if id == 7 { 1 } else { 15 }, 8);
        bits.push(model, 10);
        if id != 7 {
            bits.push(6, 4); // MOVETYPE_TOSS
            bits.push(1, 3); // SOLID_TRIGGER
            bits.push(owner, 5);
        }
    }
    bits.push(0, 16);
    [
        server_info("maps/de_dust2.bsp"),
        description("entity_state_player_t", &[("weaponmodel", 8, 10, 1)]),
        description(
            "entity_state_t",
            &[
                ("modelindex", 8, 10, 1),
                ("movetype", 8, 4, 1),
                ("solid", 8, 3, 1),
                ("owner", 8, 5, 1),
            ],
        ),
        models(&[(9, "models/p_usp.mdl"), (10, "models/w_glock18.mdl")]),
        player(7, "Nova"),
        vec![Op::SVC_PACKETENTITIES, 3, 0],
        bits.finish(),
    ]
    .concat()
}

fn snapshot(id: u16, write: impl FnOnce(&mut Bits)) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.push(0, 1); // Not the single-bit next-index shorthand
    bits.push(1, 1);
    bits.push(u32::from(id), 11);
    bits.push(0, 2); // Normal entity and its own baseline
    write(&mut bits);
    bits.push(0, 16);
    let mut out = vec![Op::SVC_PACKETENTITIES, 1, 0];
    out.extend(bits.finish());
    out
}

pub fn update(from: u8, id: u16, x: Option<i16>) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.push(u32::from(x.is_none()), 1);
    bits.push(1, 1);
    bits.push(u32::from(id), 11);
    if let Some(x) = x {
        bits.push(0, 1);
        position(&mut bits, x);
    }
    bits.push(0, 16);
    let mut out = vec![Op::SVC_DELTAPACKETENTITIES, u8::from(x.is_some()), 0, from];
    out.extend(bits.finish());
    out
}

pub fn datagram(sequence: u32, commands: Vec<u8>) -> Vec<u8> {
    let mut bytes = sequence.to_le_bytes().to_vec();
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(commands);
    bytes
}

pub async fn feed(
    ctx: &SharedContext,
    sequence: u32,
    commands: Vec<u8>,
    replay: bool,
) -> anyhow::Result<Packet> {
    Ok(exchange(ctx, sequence, commands, replay).await?.0)
}

pub async fn exchange(
    ctx: &SharedContext,
    sequence: u32,
    commands: Vec<u8>,
    replay: bool,
) -> anyhow::Result<(Packet, Vec<Packet>)> {
    let mut sent = Vec::new();
    let mut bytes = datagram(sequence, commands);
    let mut packet = Cs16Plugin::default()
        .get_reader()
        .read(&mut bytes, &*ctx.read().await)?;
    #[cfg(not(any(feature = "recording", feature = "replay")))]
    assert!(!replay);
    #[cfg(any(feature = "recording", feature = "replay"))]
    if replay {
        use crate::plugins::utils::session;
        let (body, _) = session::incoming(&packet)?;
        packet = session::decode_incoming(&body)?;
    }
    for mut processor in Processors.get_processors() {
        if let Some(outputs) = processor.process(&mut packet, ctx.clone()).await? {
            for out in outputs {
                if let HandlerOutput::Packets(batch) = out {
                    sent.extend(batch);
                } else if let HandlerOutput::Requests(requests) = out {
                    for request in requests {
                        if let Request::SetContext(Some(update)) = request {
                            let mut guard = ctx.write().await;
                            update(&mut guard);
                            crate::client::plugin::notify_observer(PLUGIN_LABEL, &guard);
                        }
                    }
                }
            }
        }
    }
    Ok((packet, sent))
}
