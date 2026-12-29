// ReHLDS engine/common.cpp, COM_Munge2 and COM_UnMunge2. Only complete
// little-endian words are transformed. A 1-3 byte tail is sent verbatim.
const CHANNEL: [u8; 16] = [
    0x05, 0x61, 0x7a, 0xed, 0x1b, 0xca, 0x0d, 0x9b, 0x4a, 0xf1, 0x64, 0xc7, 0xb5, 0x8e, 0xdf, 0xa0,
];

// COM_Munge uses table 1 and the full sequence or spawn count inside
// clc_move and clc_fileconsistency, before the outer COM_Munge2 pass.
const COMMAND: [u8; 16] = [
    0x7a, 0x64, 0x05, 0xf1, 0x1b, 0x9b, 0xa0, 0xb5, 0xca, 0xed, 0x61, 0x0d, 0x4a, 0xdf, 0x8e, 0xc7,
];

fn mask(i: usize, table: &[u8]) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|j| {
        0xa5 | ((j << j) | j) as u8 | table[(i + j) & 15]
    }))
}

pub fn encode(data: &mut [u8], sequence: u8) {
    transform(data, u32::from(sequence), &CHANNEL);
}

pub fn command(data: &mut [u8], sequence: u32) {
    transform(data, sequence, &COMMAND);
}

fn transform(data: &mut [u8], seq: u32, table: &[u8; 16]) {
    for (i, chunk) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let word = u32::from_le_bytes(*chunk);
        *chunk = ((word ^ !seq).swap_bytes() ^ mask(i, table) ^ seq).to_le_bytes();
    }
}

pub fn decode(data: &mut [u8], sequence: u8) {
    let seq = u32::from(sequence);
    for (i, chunk) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let word = u32::from_le_bytes(*chunk);
        *chunk = ((word ^ seq ^ mask(i, &CHANNEL)).swap_bytes() ^ !seq).to_le_bytes();
    }
}

// Server::ParseServerinfo first unmunges the map CRC with the zero-based
// client slot and table 3. The spawn command instead uses the map generation
// and table 2 (Server::ParseResourceList). Both use the low byte of ~index.
pub fn map_crc(value: u32, slot: u8) -> u32 {
    let seq = u32::from(!slot);
    (value ^ seq ^ mask(0, &[0x20, 0x07, 0x13, 0x61])).swap_bytes() ^ !seq
}

pub fn spawn_crc(crc: u32, generation: i32) -> i32 {
    let mut bytes = crc.to_le_bytes();
    encode(&mut bytes, !generation as u8);
    i32::from_le_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_words_and_short_tail_round_trip() {
        for sequence in [0, 1, 127, 255] {
            let input: Vec<u8> = (0..83).collect();
            let mut wire = input.clone();
            encode(&mut wire, sequence);
            assert_ne!(input, wire);
            assert_eq!(input[80..], wire[80..]);
            decode(&mut wire, sequence);
            assert_eq!(wire, input);
        }
    }
}
