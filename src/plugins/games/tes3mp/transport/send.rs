use anyhow::{Result, ensure};
use byteorder::{BigEndian as BE, LittleEndian as LE, ReadBytesExt, WriteBytesExt};
use std::time::{Duration, Instant};

use super::advance;

#[derive(Default)]
pub(super) struct Sender {
    datagram: u32,
    reliable: u32,
    order: [u32; 3],
    pending: Vec<Sent>,
    split_id: u16,
    pub out: Vec<Vec<u8>>,
}

struct Sent {
    frame: Vec<u8>,
    numbers: Vec<u32>,
    last: Instant,
}

fn next(index: &mut u32) -> [u8; 3] {
    let [a, b, c, _] = index.to_le_bytes();
    *index = advance(*index);
    [a, b, c]
}

impl Sender {
    fn send_frame(&mut self, frame: &[u8]) -> u32 {
        let number = self.datagram;
        let mut data = Vec::with_capacity(4 + frame.len());
        data.push(0x84);
        data.extend(next(&mut self.datagram));
        data.extend(frame);
        self.out.push(data);
        number
    }

    pub fn pong(&mut self, ping: &[u8], time: u64) {
        let mut frame = vec![0, 0, 136, 3]; // UNRELIABLE, 17 bytes, ID_CONNECTED_PONG
        frame.extend(ping);
        frame.extend(time.to_be_bytes());
        self.send_frame(&frame);
    }

    pub fn reliable(
        &mut self,
        channel: Option<usize>,
        body: &[u8],
        bits: usize,
        mtu: usize,
    ) -> Result<()> {
        ensure!(
            bits.div_ceil(8) == body.len() && bits > 0,
            "Invalid TES3MP payload length"
        );
        // IPv4 + UDP (28), datagram (4), ordered frame (10), split header (10).
        let chunk = mtu - 52;
        let count = body.len().div_ceil(chunk);
        let order = channel.map(|id| next(&mut self.order[id]));
        for (index, data) in body.chunks(chunk).enumerate() {
            let mut mode = if channel.is_some() { 0x60 } else { 0x40 };
            if count > 1 {
                mode |= 0x10;
            }
            let mut frame = vec![mode];
            frame.write_u16::<BE>(((bits - index * chunk * 8).min(data.len() * 8)) as u16)?;
            frame.extend(next(&mut self.reliable));
            if let (Some(id), Some(order)) = (channel, order) {
                frame.extend(order);
                frame.push(id as u8);
            }
            if count > 1 {
                frame.write_u32::<BE>(count as u32)?;
                frame.write_u16::<BE>(self.split_id)?;
                frame.write_u32::<BE>(index as u32)?;
            }
            frame.extend(data);
            let number = self.send_frame(&frame);
            self.pending.push(Sent {
                frame,
                numbers: vec![number],
                last: Instant::now(),
            });
        }
        if count > 1 {
            self.split_id = self.split_id.wrapping_add(1);
        }
        Ok(())
    }

    pub fn acknowledge(&mut self, number: u32) {
        // One single-number range in CrabNet's RangeList<uint24_t>.
        let [a, b, c, _] = number.to_le_bytes();
        self.out.push(vec![0xc0, 0, 1, 1, a, b, c]);
    }

    pub fn feedback(&mut self, mut data: &[u8], ack: bool) -> Result<()> {
        let count = data.read_u16::<BE>()?;
        for _ in 0..count {
            let single = data.read_u8()?;
            let start = data.read_u24::<LE>()?;
            let end = if single == 0 {
                data.read_u24::<LE>()?
            } else {
                start
            };
            ensure!(
                single <= 1 && start <= end,
                "Invalid CrabNet acknowledgment"
            );
            self.pending.retain_mut(|sent| {
                let hit = sent.numbers.iter().any(|n| (start..=end).contains(n));
                if hit && !ack {
                    // On NAK, allow the next maintenance tick to retry early.
                    sent.last = sent
                        .last
                        .checked_sub(Duration::from_secs(1))
                        .unwrap_or(sent.last);
                }
                !(ack && hit)
            });
        }
        Ok(())
    }

    pub fn tick(&mut self, now: Instant) -> Result<()> {
        // Local handshake retry policy. Keep every datagram number until
        // one of the attempts is acknowledged.
        let mut pending = std::mem::take(&mut self.pending);
        for sent in &mut pending {
            if now.duration_since(sent.last) < Duration::from_millis(450) {
                continue;
            }
            ensure!(
                sent.numbers.len() < 8,
                "TES3MP did not acknowledge a reliable message"
            );
            sent.numbers.push(self.send_frame(&sent.frame));
            sent.last = now;
        }
        self.pending = pending;
        Ok(())
    }

    pub fn disconnect(&self) -> Vec<u8> {
        let mut last = Self {
            datagram: self.datagram,
            reliable: self.reliable,
            order: self.order,
            ..Self::default()
        };
        last.reliable(Some(0), &[21], 8, 576).unwrap();
        last.out.pop().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_keep_the_reliable_index_and_accept_a_late_ack() -> Result<()> {
        let mut sender = Sender::default();
        sender.reliable(Some(2), &[0x8e, 0], 9, 576)?;
        sender.feedback(&[0, 1, 1, 0, 0, 0], false)?;
        sender.tick(Instant::now())?;
        assert_eq!(sender.out.len(), 2);
        assert_ne!(sender.out[0][1], sender.out[1][1]);
        assert_eq!(&sender.out[0][4..], &sender.out[1][4..]);
        sender.feedback(&[0, 1, 1, 0, 0, 0], true)?;
        assert!(sender.pending.is_empty());
        Ok(())
    }

    #[test]
    fn split_writer_roundtrips_with_a_partial_last_byte() -> Result<()> {
        let mut tx = Sender::default();
        let mut rx = super::super::receive::Receiver::default();
        let data = vec![0x80; 1241];
        tx.reliable(Some(0), &data, data.len() * 8 - 7, 576)?;
        let mut messages = vec![];
        for packet in tx.out.iter().rev() {
            messages.extend(rx.receive(&packet[4..])?);
        }
        assert_eq!(messages, [data]);
        Ok(())
    }
}
