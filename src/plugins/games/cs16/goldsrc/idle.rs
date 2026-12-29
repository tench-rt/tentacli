//! A stationary GoldSrc client. SV_ParseMove needs client time to run
//! PlayerPreThink (including JoiningThink), even when all controls are up.
use anyhow::{Context, Result, ensure};
use std::time::Instant;

use super::{delta::Field, stream::BitWriter};

#[derive(Clone)]
pub struct Idle {
    field: usize,
    last: Instant,
}

impl Idle {
    pub fn new(fields: &[Field]) -> Result<Self> {
        let field = fields
            .iter()
            .position(|f| f.name == "msec")
            .context("Missing usercmd_t.msec")?;
        let time = &fields[field];
        // CS 1.6 delta.lst declares DT_BYTE with eight unscaled bits.
        // Do not assume a particular field index on a modified server.
        ensure!(
            field < 56 && time.flags == 1 && time.width == 8 && time.pre == 1.0,
            "Unsupported usercmd_t.msec encoding"
        );
        Ok(Self {
            field,
            last: Instant::now(),
        })
    }

    pub fn next(&mut self, now: Instant, sequence: u32) -> Option<Frame> {
        let elapsed = now.duration_since(self.last).as_millis();
        if elapsed == 0 {
            return None;
        }
        self.last = now;
        Some(frame(self.field, elapsed.min(255) as u8, sequence))
    }
}

pub struct Frame {
    pub bytes: Vec<u8>,
    pub msec: u8,
    pub time_bit: usize,
}

fn frame(field: usize, msec: u8, sequence: u32) -> Frame {
    // MSG_ReadUsercmd starts with a zeroed command. Only msec changes.
    // Leave all three axes, buttons, weapon selection and impulses at zero.
    let mut delta = BitWriter::default();
    let masks = field / 8 + 1;
    delta.write(masks as u32, 3);
    for i in 0..masks {
        delta.write(if i == field / 8 { 1 << (field % 8) } else { 0 }, 8);
    }
    let time_bit = 5 * 8 + delta.bit;
    delta.write(u32::from(msec), 8);
    // Length, CRC byte, loss/voice flags, backup count and one new command.
    let mut bytes = vec![0, 0, 0, 0, 1];
    bytes.extend(delta.bytes);
    bytes[0] = (bytes.len() - 2) as u8;
    bytes[1] = checksum(&bytes[2..], sequence);
    Frame {
        bytes,
        msec,
        time_bit,
    }
}

fn checksum(payload: &[u8], sequence: u32) -> u8 {
    // COM_BlockSequenceCRCByte appends four consecutive bytes starting
    // at a byte offset into the little-endian reflected CRC-32 table.
    let offset = sequence % 1020;
    let mut crc = crc32fast::Hasher::new();
    crc.update(&payload[..payload.len().min(60)]);
    for byte in offset..offset + 4 {
        let mut word = byte / 4;
        for _ in 0..8 {
            word = (word >> 1) ^ if word & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
        crc.update(&[word.to_le_bytes()[(byte % 4) as usize]]);
    }
    crc.finalize() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::games::cs16::goldsrc::{delta::read_delta, state::State, stream::Stream};

    #[test]
    fn cs16_idle_usercmd_has_only_elapsed_time() -> Result<()> {
        // Stock cstrike/delta.lst places msec second. The CRC test values
        // use the little-endian table in ReHLDS engine/crc.cpp.
        for (sequence, crc) in [(1, 16), (255, 108), (256, 40), (1021, 16)] {
            let cmd = frame(1, 50, sequence);
            assert_eq!(cmd.bytes, [6, crc, 0, 0, 1, 17, 144, 1]);
        }
        let mut state = State::default();
        let time = Field {
            name: "msec".into(),
            flags: 1,
            width: 8,
            pre: 1.,
            post: 1.,
            ..Field::default()
        };
        // A reordered table can place time in another mask byte.
        let mut fields = vec![Field::default(); 11];
        fields[10] = time;
        std::sync::Arc::make_mut(&mut state.descriptions).insert("usercmd_t".into(), fields);
        let mut idle = Idle::new(&state.descriptions["usercmd_t"])?;
        assert!(idle.next(idle.last, 1).is_none());
        let cmd = idle
            .next(idle.last + std::time::Duration::from_millis(32), 2)
            .unwrap();
        let mut input = Stream::new(cmd.bytes[5..].to_vec());
        let decoded = read_delta(&mut input, &state, "usercmd_t", "input")?;
        assert_eq!(serde_json::json!(decoded), serde_json::json!({"msec":32}));
        assert_eq!(cmd.time_bit + 8, 40 + input.bit);
        Ok(())
    }
}
