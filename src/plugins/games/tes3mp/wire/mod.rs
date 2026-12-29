//! TES3MP 0.8.1 uses CrabNet BitStream with endian conversion enabled.
//! Scalars are big-endian and bits are consumed most significant first.

mod huffman;

use anyhow::{Result, ensure};

pub(super) struct Bits<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn left(&self) -> usize {
        self.data.len() * 8 - self.pos
    }

    pub fn read(&mut self, n: usize) -> Result<u64> {
        ensure!(
            n <= 64 && n <= self.left(),
            "Short TES3MP field at bit {} (need {n})",
            self.pos
        );
        let mut v = 0;
        let end = self.pos + n;
        while self.pos < end {
            let available = 8 - self.pos % 8;
            let take = (end - self.pos).min(available);
            let b = self.data[self.pos / 8] >> (available - take);
            v = (v << take) | u64::from(b & (u8::MAX >> (8 - take)));
            self.pos += take;
        }
        Ok(v)
    }

    pub fn aligned(&mut self, n: usize) -> Result<&'a [u8]> {
        // RakString::Serialize byte-aligns the contents after its u16 length.
        let start = self.pos.div_ceil(8);
        ensure!(n <= self.data.len() - start, "Short TES3MP byte array");
        self.pos = (start + n) * 8;
        Ok(&self.data[start..start + n])
    }

    pub fn compressed<const N: usize>(&mut self) -> Result<[u8; N]> {
        // BitStream::ReadCompressed drops trailing zero bytes from the
        // network-order representation. A final byte may use just a nibble.
        let mut out = [0; N];
        for last in (1..N).rev() {
            if self.read(1)? == 0 {
                for b in &mut out[..=last] {
                    *b = self.read(8)? as u8;
                }
                return Ok(out);
            }
        }
        let width = if self.read(1)? == 0 { 8 } else { 4 };
        out[0] = self.read(width)? as u8;
        Ok(out)
    }

    pub fn string(&mut self) -> Result<String> {
        huffman::read(self)
    }
}

#[derive(Default)]
pub(super) struct Writer {
    pub bytes: Vec<u8>,
    pub bits: usize,
}

impl Writer {
    pub fn push(&mut self, v: u64, n: usize) {
        for j in (0..n).rev() {
            if self.bits.is_multiple_of(8) {
                self.bytes.push(0);
            }
            self.bytes[self.bits / 8] |= (((v >> j) & 1) as u8) << (7 - self.bits % 8);
            self.bits += 1;
        }
    }

    pub fn compressed(&mut self, data: &[u8]) {
        for last in (1..data.len()).rev() {
            if data[last] != 0 {
                self.push(0, 1);
                for b in &data[..=last] {
                    self.push(u64::from(*b), 8);
                }
                return;
            }
            self.push(1, 1);
        }
        let short = data[0] < 16;
        self.push(u64::from(short), 1);
        self.push(u64::from(data[0]), if short { 4 } else { 8 });
    }

    pub fn string(&mut self, value: &str) {
        huffman::write(self, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_client_handshake_strings() -> Result<()> {
        // Stock Linux 0.8.1 sends an empty player name before character
        // creation, then the documented default server password. 113 bits.
        let payload = [
            0xf0, 0, 0, 0, 0x24, 0x1f, 0x26, 0x27, 0xea, 0x36, 0xf7, 0x4c, 0x65, 0xca, 0x80,
        ];
        let mut input = Bits::new(&payload);
        assert_eq!(input.string()?, "");
        assert_eq!(input.string()?, "blankpassword");
        assert_eq!(input.pos, 113);
        let mut w = Writer::default();
        w.string("");
        w.string("blankpassword");
        assert_eq!(w.bits, 113);
        assert_eq!(w.bytes, payload);
        Ok(())
    }

    #[test]
    fn compressed_values_share_boundary_bytes() -> Result<()> {
        let mut w = Writer::default();
        w.push(1, 1);
        let samples = [
            [0, 0, 0, 0],
            [0xd, 0, 0, 0],
            [0xaa, 0, 0, 0],
            [0, 2, 0, 0],
            [0, 0, 0, 8],
        ];
        for v in samples {
            w.compressed(&v);
        }
        w.string("Балмора");
        let mut input = Bits::new(&w.bytes);
        assert_eq!(input.read(1)?, 1);
        for v in samples {
            assert_eq!(input.compressed::<4>()?, v);
        }
        assert_eq!(input.string()?, "Балмора");
        assert_eq!(input.pos, w.bits);
        for n in 0..w.bytes.len() {
            let mut short = Bits::new(&w.bytes[..n]);
            assert!(
                (|| -> Result<()> {
                    short.read(1)?;
                    for _ in samples {
                        short.compressed::<4>()?;
                    }
                    short.string()?;
                    Ok(())
                })()
                .is_err()
            );
        }
        Ok(())
    }
}
