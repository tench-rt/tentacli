use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use super::super::opcodes::Opcode;

// NetworkPacket divides a game message into 992-byte chunks. Only index 0
// carries the type and optional System.nanoTime value. Both header flags
// occupy the first byte (ByteIterator keeps its bit index across numbers).
const CHUNK: usize = 992;
const SPLIT: u8 = 1;
const TIMESTAMP: u8 = 2;

// Observer limits for incomplete messages. Vanilla sends terrain in small
// bursts. Never allocate a whole declared body when one fragment arrives.
const MAX_PARTS: usize = 1024;
const MAX_PENDING: usize = 32;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(5);

struct Pending {
    expires: Instant,
    chunks: Vec<Option<Vec<u8>>>,
    missing: usize,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct Frames {
    pending: HashMap<u32, Pending>,
    bytes: usize,
}

impl Frames {
    pub fn expire(&mut self, now: Instant) {
        self.pending.retain(|_, msg| {
            if msg.expires > now {
                return true;
            }
            self.bytes -= msg.bytes;
            false
        });
    }

    pub fn receive(&mut self, mut data: &[u8]) -> Result<Option<Vec<u8>>> {
        let flags = take::<1>(&mut data)?[0];
        let split = flags & SPLIT != 0;
        let (id, index, count) = if split {
            let id = u32::from_be_bytes(take(&mut data)?);
            let index = u16::from_be_bytes(take(&mut data)?) as usize;
            let count = u16::from_be_bytes(take(&mut data)?) as usize;
            ensure!(
                id != 0 && (2..=MAX_PARTS).contains(&count) && index < count,
                "Invalid Necesse fragment index"
            );
            (id, index, count)
        } else {
            (0, 0, 1)
        };
        let mut bytes = Vec::new();
        if index == 0 {
            let kind = take::<2>(&mut data)?;
            bytes.extend(kind);
            if flags & TIMESTAMP != 0 {
                take::<8>(&mut data)?;
            }
        }
        ensure!(
            data.len() <= CHUNK && (index + 1 == count || data.len() == CHUNK),
            "Invalid Necesse fragment length"
        );
        bytes.extend(data);
        if !split {
            return Ok(Some(bytes));
        }

        if !self.pending.contains_key(&id) && self.pending.len() >= MAX_PENDING {
            return Ok(None);
        }
        let msg = self.pending.entry(id).or_insert_with(|| Pending {
            expires: Instant::now() + TTL,
            chunks: vec![None; count],
            missing: count,
            bytes: 0,
        });
        ensure!(
            count == msg.chunks.len(),
            "Conflicting Necesse fragment count"
        );
        if let Some(previous) = &msg.chunks[index] {
            ensure!(previous == &bytes, "Conflicting duplicate Necesse fragment");
            return Ok(None);
        }
        if self.bytes + bytes.len() > MAX_BYTES {
            return Ok(None);
        }
        self.bytes += bytes.len();
        msg.bytes += bytes.len();
        msg.chunks[index] = Some(bytes);
        msg.missing -= 1;
        if msg.missing != 0 {
            return Ok(None);
        }
        let msg = self.pending.remove(&id).unwrap();
        self.bytes -= msg.bytes;
        let mut full = Vec::with_capacity(msg.bytes);
        for chunk in msg.chunks.into_iter().flatten() {
            full.extend(chunk);
        }
        Ok(Some(full))
    }
}

fn take<const N: usize>(data: &mut &[u8]) -> Result<[u8; N]> {
    let (value, rest) = data
        .split_first_chunk()
        .ok_or_else(|| anyhow::anyhow!("Short Necesse datagram"))?;
    *data = rest;
    Ok(*value)
}

pub(super) fn frame(op: u16, body: &[u8]) -> Vec<u8> {
    // All observer requests are shorter than one chunk and untimestamped.
    debug_assert!(body.len() <= CHUNK);
    let mut bytes = vec![0];
    bytes.extend(op.to_be_bytes());
    bytes.extend(body);
    bytes
}

pub(super) fn disconnect(slot: u8) -> Vec<u8> {
    // PacketDisconnect.Code.CLIENT_DISCONNECT and a content packet containing
    // the empty UTF-16 message. Do not send a disconnect for another slot.
    frame(Opcode::DISCONNECT, &[slot, 13, 0, 0, 0, 2, 0, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reassembles_out_of_order_with_duplicate_and_timestamp() -> Result<()> {
        let mut frames = Frames::default();
        // Two chunks, group 9, type 262. The final chunk can arrive first.
        let tail = [1, 0, 0, 0, 9, 0, 1, 0, 2, 7, 8];
        let mut head = vec![3, 0, 0, 0, 9, 0, 0, 0, 2, 1, 6];
        head.extend(42i64.to_be_bytes());
        head.extend([4; CHUNK]);
        for _ in 0..2 {
            assert!(frames.receive(&tail)?.is_none());
        }
        assert_eq!(
            frames.receive(&frame(2, &[0; 4]))?,
            Some(vec![0, 2, 0, 0, 0, 0])
        );
        let result = frames.receive(&head)?.unwrap();
        assert_eq!(&result[..3], &[1, 6, 4]);
        assert_eq!(&result[CHUNK + 2..], &[7, 8]);
        assert_eq!(frames.bytes, 0);
        Ok(())
    }

    #[test]
    fn expires_partial_messages_and_rejects_bad_headers() -> Result<()> {
        let mut frames = Frames::default();
        assert!(frames.receive(&[1, 0, 0, 0, 9, 0, 1, 0, 2, 7]).is_ok());
        frames.expire(Instant::now() + TTL);
        assert!(frames.pending.is_empty());
        assert_eq!(frames.bytes, 0);
        assert!(frames.receive(&[1, 0, 0, 0, 2, 0, 2, 0, 2]).is_err());
        assert!(frames.receive(&[1, 0, 0, 0, 2, 0, 1, 255, 255]).is_err());
        assert!(frames.receive(&[2, 0, 2, 0, 0]).is_err());
        Ok(())
    }
}
