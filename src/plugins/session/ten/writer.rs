use super::*;
use std::io::{Read, Write};

// Keep a time query local even during quiet periods. Cap bursts independently.
const WINDOW_MS: u64 = 10_000;
const BLOCK_BYTES: usize = 1024 * 1024;

pub struct Writer<W> {
    output: W,
    bytes: Vec<u8>,
    pending: u32,
    start: u64,
    last: u64,
    records: u64,
    offset: u64,
    index: Vec<IndexEntry>,
    limit: u64,
}

impl<W: Write> Writer<W> {
    pub fn new(mut output: W, started_ms: u64) -> io::Result<Self> {
        let mut header = Vec::from(*MAGIC);
        header.extend(started_ms.to_le_bytes());
        header.extend(crc32fast::hash(&header).to_le_bytes());
        output.write_all(&header)?;
        Ok(Self {
            output,
            bytes: Vec::new(),
            pending: 0,
            start: 0,
            last: 0,
            records: 0,
            offset: HEADER_SIZE,
            index: Vec::new(),
            limit: u64::MAX,
        })
    }

    pub fn output(&self) -> &W {
        &self.output
    }

    /// Limit the complete file, including the final index. A full stream can
    /// still be sealed at the last committed block and copied to another file.
    pub fn set_size_limit(&mut self, bytes: u64) -> io::Result<()> {
        if bytes < self.committed_size() {
            return Err(invalid("TEN size limit below committed size"));
        }
        self.limit = bytes;
        Ok(())
    }

    /// Returns the stable zero-based record number. Discard the writer on I/O errors.
    pub fn push(&mut self, record: Record<'_>) -> io::Result<u64> {
        if record.data.len() > MAX_PLAIN - RECORD_HEADER {
            return Err(invalid("TEN record too large"));
        }
        if record.elapsed_ms < self.last {
            return Err(invalid("TEN timestamps must be nondecreasing"));
        }
        if self.pending != 0
            && (record.elapsed_ms / WINDOW_MS != self.start / WINDOW_MS
                || self.bytes.len() + RECORD_HEADER + record.data.len() > BLOCK_BYTES)
        {
            self.close_block()?;
        }
        if self.pending == 0 {
            self.start = record.elapsed_ms;
        }
        self.last = record.elapsed_ms;
        self.bytes.extend(record.elapsed_ms.to_le_bytes());
        self.bytes.extend(record.stream.to_le_bytes());
        self.bytes.push(record.tag);
        self.bytes.extend((record.data.len() as u32).to_le_bytes());
        self.bytes.extend_from_slice(record.data);
        self.pending += 1;
        self.records += 1;
        Ok(self.records - 1)
    }

    fn close_block(&mut self) -> io::Result<()> {
        if self.pending == 0 {
            return Ok(());
        }
        if self.index.len() >= MAX_BLOCKS {
            return Err(invalid("TEN index full"));
        }
        let packed = zstd::stream::encode_all(self.bytes.as_slice(), 3)?;
        let mut head = Vec::from(*BLOCK);
        head.extend(self.pending.to_le_bytes());
        head.extend((self.bytes.len() as u32).to_le_bytes());
        head.extend((packed.len() as u32).to_le_bytes());
        head.extend(crc32fast::hash(&self.bytes).to_le_bytes());
        let increase = (head.len() + packed.len() + ENTRY_SIZE) as u64;
        if increase > self.limit - self.committed_size() {
            self.bytes.clear();
            self.records -= u64::from(self.pending);
            self.pending = 0;
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "TEN size limit reached",
            ));
        }
        self.output.write_all(&head)?;
        self.output.write_all(&packed)?;
        self.index.push(IndexEntry {
            first_ms: self.start,
            last_ms: self.last,
            offset: self.offset,
            first_record: self.records - self.pending as u64,
        });
        self.offset += (head.len() + packed.len()) as u64;
        self.pending = 0;
        self.bytes.clear();
        Ok(())
    }

    /// Bytes in closed blocks, including the header and space for their final index.
    pub fn committed_size(&self) -> u64 {
        self.offset + (self.index.len() * ENTRY_SIZE) as u64 + FOOTER_SIZE
    }

    pub fn record_count(&self) -> u64 {
        self.records
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.close_block()?;
        self.output.flush()
    }

    /// Close the current block. The prefix is immutable, even as capture continues.
    pub fn checkpoint(&mut self) -> io::Result<Checkpoint> {
        self.flush()?;
        Ok(Checkpoint {
            size: self.offset,
            index: self.index.clone(),
        })
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.close_block()?;
        write_footer(&mut self.output, &self.index)?;
        Ok(self.output)
    }
}

pub struct Checkpoint {
    size: u64,
    index: Vec<IndexEntry>,
}

impl Checkpoint {
    /// Source must be an independent reader at the start of the same stream.
    pub fn copy_to(&self, source: impl Read, mut output: impl Write) -> io::Result<()> {
        let copied = io::copy(&mut source.take(self.size), &mut output)?;
        if copied != self.size {
            return Err(invalid("Incomplete TEN checkpoint"));
        }
        write_footer(&mut output, &self.index)
    }
}

fn write_footer(output: &mut impl Write, index: &[IndexEntry]) -> io::Result<()> {
    let mut crc = crc32fast::Hasher::new();
    for entry in index {
        for field in [
            entry.first_ms,
            entry.last_ms,
            entry.offset,
            entry.first_record,
        ] {
            let bytes = field.to_le_bytes();
            crc.update(&bytes);
            output.write_all(&bytes)?;
        }
    }
    output.write_all(&(index.len() as u32).to_le_bytes())?;
    output.write_all(&crc.finalize().to_le_bytes())?;
    output.write_all(END)?;
    output.flush()
}
