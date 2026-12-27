use super::*;
use std::io::{Read, Seek, SeekFrom};

pub struct Reader<R> {
    input: R,
    started_ms: u64,
    index: Vec<IndexEntry>,
    data_end: u64,
    recovered: bool,
}

impl<R: Read + Seek> Reader<R> {
    /// An interrupted file without a trailer is scanned up to the last complete block.
    /// A corrupt complete block or index is an error, never a silently skipped record.
    pub fn open(mut input: R) -> io::Result<Self> {
        input.rewind()?;
        let mut header = [0; HEADER_SIZE as usize];
        input.read_exact(&mut header)?;
        if &header[..4] != MAGIC || crc32fast::hash(&header[..12]) != number(&header[12..]) {
            return Err(invalid("Invalid TEN header or unsupported version"));
        }
        let end = input.seek(SeekFrom::End(0))?;
        let mut reader = Self {
            input,
            started_ms: long(&header[4..]),
            index: Vec::new(),
            data_end: HEADER_SIZE,
            recovered: false,
        };
        let mut footer = [0; FOOTER_SIZE as usize];
        reader.input.seek(SeekFrom::End(-(FOOTER_SIZE as i64)))?;
        reader.input.read_exact(&mut footer)?;
        if &footer[8..] == END {
            let count = number(&footer) as usize;
            if count > MAX_BLOCKS || (count * ENTRY_SIZE) as u64 + HEADER_SIZE + FOOTER_SIZE > end {
                return Err(invalid("Invalid TEN index size"));
            }
            reader.data_end = end - FOOTER_SIZE - (count * ENTRY_SIZE) as u64;
            reader.input.seek(SeekFrom::Start(reader.data_end))?;
            reader.read_index(count, number(&footer[4..]))?;
        } else {
            reader.recovered = true;
            reader.recover(end)?;
        }
        Ok(reader)
    }

    fn read_index(&mut self, count: usize, checksum: u32) -> io::Result<()> {
        let mut crc = crc32fast::Hasher::new();
        let mut buf = [0; ENTRY_SIZE];
        for _ in 0..count {
            self.input.read_exact(&mut buf)?;
            crc.update(&buf);
            let entry = IndexEntry {
                first_ms: long(&buf),
                last_ms: long(&buf[8..]),
                offset: long(&buf[16..]),
                first_record: long(&buf[24..]),
            };
            let ordered = match self.index.last() {
                None => entry.first_record == 0 && entry.offset == HEADER_SIZE,
                Some(prev) => {
                    entry.first_ms >= prev.last_ms
                        && entry.offset > prev.offset
                        && entry.first_record > prev.first_record
                }
            };
            if !ordered || entry.last_ms < entry.first_ms || entry.offset >= self.data_end {
                return Err(invalid("Invalid TEN block order"));
            }
            self.index.push(entry);
        }
        if crc.finalize() != checksum || (count == 0 && self.data_end != HEADER_SIZE) {
            return Err(invalid("Corrupt TEN index"));
        }
        Ok(())
    }

    fn recover(&mut self, end: u64) -> io::Result<()> {
        self.input.seek(SeekFrom::Start(HEADER_SIZE))?;
        let mut first_record = 0;
        while end - self.data_end >= BLOCK_HEADER as u64 {
            let mut head = [0; BLOCK_HEADER];
            self.input.read_exact(&mut head)?;
            if &head[..4] != BLOCK {
                // A crash during finalization can leave a partial index here.
                break;
            }
            let size = BLOCK_HEADER as u64 + number(&head[12..]) as u64;
            if size > end - self.data_end {
                break;
            }
            let block = Block::decode(&mut self.input, &head)?;
            if self.index.len() >= MAX_BLOCKS
                || self
                    .index
                    .last()
                    .is_some_and(|prev| prev.last_ms > block.first_ms())
            {
                return Err(invalid("Invalid TEN block sequence"));
            }
            self.index.push(IndexEntry {
                first_ms: block.first_ms(),
                last_ms: block.last_ms,
                offset: self.data_end,
                first_record,
            });
            first_record += block.count as u64;
            self.data_end += size;
        }
        Ok(())
    }

    pub fn started_ms(&self) -> u64 {
        self.started_ms
    }

    pub fn recovered(&self) -> bool {
        self.recovered
    }

    pub fn index(&self) -> &[IndexEntry] {
        &self.index
    }

    pub fn read_block(&mut self, position: usize) -> io::Result<Block> {
        let entry = self
            .index
            .get(position)
            .ok_or_else(|| invalid("Unknown TEN block"))?;
        let next = self.index.get(position + 1);
        let end = next.map_or(self.data_end, |n| n.offset);
        self.input.seek(SeekFrom::Start(entry.offset))?;
        let mut head = [0; BLOCK_HEADER];
        self.input.read_exact(&mut head)?;
        if end - entry.offset != BLOCK_HEADER as u64 + number(&head[12..]) as u64
            || next
                .is_some_and(|n| n.first_record - entry.first_record != number(&head[4..]) as u64)
        {
            return Err(invalid("TEN block size or sequence mismatch"));
        }
        let block = Block::decode(&mut self.input, &head)?;
        if block.first_ms() != entry.first_ms || block.last_ms != entry.last_ms {
            return Err(invalid("TEN timestamp mismatch"));
        }
        Ok(block)
    }
}

/// A verified block. Iteration borrows its buffer without allocating per packet.
pub struct Block {
    bytes: Vec<u8>,
    last_ms: u64,
    count: usize,
}

impl Block {
    fn decode(input: &mut impl Read, head: &[u8]) -> io::Result<Self> {
        let count = number(&head[4..]) as usize;
        let size = number(&head[8..]) as usize;
        let packed = number(&head[12..]) as usize;
        if &head[..4] != BLOCK
            || size > MAX_PLAIN
            || count == 0
            || count > size / RECORD_HEADER
            || packed == 0
            || packed > MAX_PACKED
        {
            return Err(invalid("Invalid TEN block header"));
        }
        let mut decoder = zstd::stream::Decoder::new(input.take(packed as u64))?;
        // Never allow an untrusted frame to request a window larger than MAX_PLAIN.
        decoder.window_log_max(MAX_PLAIN.ilog2())?;
        let mut bytes = Vec::with_capacity(size);
        decoder.take(size as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() != size || crc32fast::hash(&bytes) != number(&head[16..]) {
            return Err(invalid("Corrupt TEN block"));
        }
        let mut remaining = bytes.as_slice();
        let mut last_ms = 0;
        for _ in 0..count {
            if remaining.len() < RECORD_HEADER || long(remaining) < last_ms {
                return Err(invalid("Invalid TEN record"));
            }
            last_ms = long(remaining);
            let n = number(&remaining[11..]) as usize;
            remaining = remaining[RECORD_HEADER..]
                .get(n..)
                .ok_or_else(|| invalid("Truncated TEN record"))?;
        }
        if !remaining.is_empty() {
            return Err(invalid("Trailing bytes in TEN block"));
        }
        Ok(Self {
            bytes,
            last_ms,
            count,
        })
    }

    fn first_ms(&self) -> u64 {
        long(&self.bytes)
    }

    pub fn records(&self) -> impl ExactSizeIterator<Item = Record<'_>> {
        let mut remaining = self.bytes.as_slice();
        (0..self.count).map(move |_| {
            let size = number(&remaining[11..]) as usize;
            let data = &remaining[RECORD_HEADER..RECORD_HEADER + size];
            let record = Record {
                elapsed_ms: long(remaining),
                stream: u16::from_le_bytes([remaining[8], remaining[9]]),
                tag: remaining[10],
                data,
            };
            remaining = &remaining[RECORD_HEADER + size..];
            record
        })
    }
}
