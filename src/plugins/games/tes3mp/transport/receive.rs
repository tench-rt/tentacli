//! Receiving side of CrabNet's ReliabilityLayer. A single UDP datagram
//! can finish a split packet and carry several unrelated messages.

use anyhow::{Result, ensure};
use byteorder::{BigEndian as BE, LittleEndian as LE, ReadBytesExt};
use std::collections::{HashMap, HashSet, VecDeque};

use super::{HALF, advance, distance};

// Local resource budgets. TES3MP map tiles and dynamic records can span
// many datagrams, but arbitrary advertised split counts must not allocate.
const WINDOW: usize = 4096;
const MAX_BUFFERED: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Receiver {
    recent: HashSet<u32>,
    history: VecDeque<u32>,
    splits: HashMap<u16, Split>,
    lanes: [Lane; 32],
    buffered: usize,
    queued: usize,
}

#[derive(Default)]
struct Lane {
    next: u32,
    sequence: u32,
    pending: HashMap<u32, Vec<u8>>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
struct Order {
    channel: usize,
    index: u32,
    sequence: Option<u32>,
}

struct Split {
    order: Option<Order>,
    count: u32,
    parts: HashMap<u32, Vec<u8>>,
}

impl Receiver {
    fn reserve(&mut self, size: usize) -> Result<()> {
        ensure!(
            self.queued < WINDOW && size <= MAX_BUFFERED - self.buffered,
            "TES3MP reassembly queue full"
        );
        self.queued += 1;
        self.buffered += size;
        Ok(())
    }

    pub fn receive(&mut self, mut input: &[u8]) -> Result<Vec<Vec<u8>>> {
        let mut delivered = Vec::new();
        while !input.is_empty() {
            let header = input.read_u8()?;
            // Three reliability bits and a split bit, padded to a byte.
            let mode = header >> 5;
            let bits = input.read_u16::<BE>()? as usize;
            ensure!(mode <= 4 && bits > 0, "Invalid CrabNet reliability header");
            let number = matches!(mode, 2..=4)
                .then(|| input.read_u24::<LE>())
                .transpose()?;
            let sequence = matches!(mode, 1 | 4)
                .then(|| input.read_u24::<LE>())
                .transpose()?;
            let order = if mode == 3 || sequence.is_some() {
                let index = input.read_u24::<LE>()?;
                let channel = usize::from(input.read_u8()?);
                ensure!(
                    channel < self.lanes.len(),
                    "Invalid CrabNet ordering channel"
                );
                Some(Order {
                    channel,
                    index,
                    sequence,
                })
            } else {
                None
            };
            let split = if header & 0x10 != 0 {
                let count = input.read_u32::<BE>()?;
                let id = input.read_u16::<BE>()?;
                let part = input.read_u32::<BE>()?;
                ensure!(
                    part < count
                        && count as usize <= WINDOW
                        && (part + 1 == count || bits.is_multiple_of(8)),
                    "Invalid CrabNet fragment"
                );
                Some((count, id, part))
            } else {
                None
            };
            let (body, next) = input
                .split_at_checked(bits.div_ceil(8))
                .ok_or_else(|| anyhow::anyhow!("Truncated CrabNet message"))?;
            input = next;
            if let Some(n) = number {
                // A retransmission uses a new datagram number but keeps the
                // original reliable message number.
                if !self.recent.insert(n) {
                    continue;
                }
                self.history.push_back(n);
                if self.history.len() > WINDOW {
                    self.recent.remove(&self.history.pop_front().unwrap());
                }
            }
            if let Some(order) = order {
                let gap = distance(order.index, self.lanes[order.channel].next);
                if gap >= HALF {
                    continue;
                }
                ensure!(gap < WINDOW as u32, "CrabNet ordering window exceeded");
            }
            let message = if let Some((count, id, part)) = split {
                if let Some(group) = self.splits.get(&id) {
                    ensure!(
                        group.order == order && group.count == count,
                        "Conflicting CrabNet fragments"
                    );
                    if group.parts.contains_key(&part) {
                        continue;
                    }
                }
                self.reserve(body.len())?;
                let group = self.splits.entry(id).or_insert_with(|| Split {
                    order,
                    count,
                    parts: HashMap::new(),
                });
                group.parts.insert(part, body.to_vec());
                if group.parts.len() != count as usize {
                    continue;
                }
                let mut group = self.splits.remove(&id).unwrap();
                let mut complete = Vec::new();
                for i in 0..count {
                    complete.extend(group.parts.remove(&i).unwrap());
                }
                self.buffered -= complete.len();
                self.queued -= count as usize;
                complete
            } else {
                body.to_vec()
            };
            let Some(order) = order else {
                delivered.push(message);
                continue;
            };
            let lane = &mut self.lanes[order.channel];
            if let Some(sequence) = order.sequence {
                // A sequenced update can replace an older one in its slot.
                if order.index == lane.next && distance(sequence, lane.sequence) < HALF {
                    lane.sequence = advance(sequence);
                    delivered.push(message);
                }
            } else if order.index != lane.next {
                if !lane.pending.contains_key(&order.index) {
                    self.reserve(message.len())?;
                    self.lanes[order.channel]
                        .pending
                        .insert(order.index, message);
                }
            } else {
                delivered.push(message);
                lane.sequence = 0;
                lane.next = advance(lane.next);
                while let Some(ready) = lane.pending.remove(&lane.next) {
                    self.buffered -= ready.len();
                    self.queued -= 1;
                    delivered.push(ready);
                    lane.next = advance(lane.next);
                }
            }
        }
        Ok(delivered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use byteorder::WriteBytesExt;

    fn ordered(number: u32, order: u32, channel: u8, fragment: Option<u32>, byte: u8) -> Vec<u8> {
        let mut frame = vec![if fragment.is_some() { 0x70 } else { 0x60 }, 0, 8];
        frame.write_u24::<LE>(number).unwrap();
        frame.write_u24::<LE>(order).unwrap();
        frame.push(channel);
        if let Some(i) = fragment {
            frame.extend(2u32.to_be_bytes());
            frame.extend(42u16.to_be_bytes());
            frame.extend(i.to_be_bytes());
        }
        frame.push(byte);
        frame
    }

    #[test]
    fn split_messages_do_not_block_other_channels() -> Result<()> {
        let mut rx = Receiver::default();
        let second = ordered(1, 0, 1, Some(1), 2);
        let mut batch = second.clone();
        batch.extend(ordered(2, 1, 1, None, 3));
        batch.extend(ordered(3, 0, 2, None, 4));
        assert_eq!(rx.receive(&batch)?, [vec![4]]);
        assert!(rx.receive(&second)?.is_empty());
        assert_eq!(
            rx.receive(&ordered(0, 0, 1, Some(0), 1))?,
            [vec![1, 2], vec![3]]
        );
        assert_eq!((rx.queued, rx.buffered), (0, 0));
        assert!(rx.receive(&batch)?.is_empty());
        Ok(())
    }

    #[test]
    fn malformed_split_headers_are_rejected_before_allocation() {
        let mut data = ordered(1, 0, 0, Some(1), 2);
        for n in 1..data.len() {
            assert!(Receiver::default().receive(&data[..n]).is_err());
        }
        data[10..14].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(Receiver::default().receive(&data).is_err());
    }
}
