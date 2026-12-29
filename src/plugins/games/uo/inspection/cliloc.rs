//! Classic localized strings, including the compressed 7.0.104+ distribution.
use std::cmp::Reverse;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

use tempfile::NamedTempFile;

#[derive(Default)]
pub(super) struct Cliloc {
    text: String,
    entries: Vec<(u32, Range<usize>)>,
}

impl Cliloc {
    pub fn read(bytes: &[u8], cache: Option<&Path>) -> Option<Self> {
        if bytes.get(3) != Some(&0x8E) {
            return Self::parse(bytes);
        }

        // The cache contains only the expanded client file. Check both the
        // compressed source and the cached data, even after a same-size patch.
        let checksum = crc32fast::hash(bytes).to_le_bytes();
        if let Some(path) = cache
            && let Some(data) = super::catalog::read(path, bytes.len() as u64)
            && let Some((header, contents)) = data.split_at_checked(8)
            && header[..4] == checksum
            && header[4..] == crc32fast::hash(contents).to_le_bytes()
            && let Some(entries) = Self::parse(contents)
        {
            return Some(entries);
        }

        let data = decompress(bytes.get(4..)?)?;
        let entries = Self::parse(&data)?;
        if let Some(path) = cache {
            let _ = write_cache(path, checksum, &data);
        }
        Some(entries)
    }

    fn parse(data: &[u8]) -> Option<Self> {
        let mut rest = data.get(6..)?;
        let mut entries = Vec::new();
        let mut text = String::with_capacity(rest.len());
        while !rest.is_empty() {
            let (header, content) = rest.split_at_checked(7)?;
            let id = u32::from_le_bytes(header[..4].try_into().ok()?);
            let len = u16::from_le_bytes([header[5], header[6]]) as usize;
            let (value, next) = content.split_at_checked(len)?;
            if !value.is_empty() {
                let start = text.len();
                text.push_str(&String::from_utf8_lossy(value));
                entries.push((id, start..text.len()));
            }
            rest = next;
        }
        // Stock tables are already in ID order. Keep the last nonempty
        // definition for duplicates in custom files.
        if !entries.is_sorted_by_key(|entry| entry.0) {
            entries.sort_by_key(|entry| entry.0);
        }
        Some(Self { text, entries })
    }

    fn entry(&self, id: u32) -> Option<&str> {
        let end = self.entries.partition_point(|entry| entry.0 <= id);
        let (key, span) = self.entries[..end].last()?;
        (*key == id).then(|| &self.text[span.clone()])
    }

    fn lookup(&self, id: u32) -> Option<&str> {
        match id {
            1042971 | 1070722 => Some("~1~"),
            1050039 => Some("~1~ ~2~"),
            1050045 => Some("~1~~2~~3~"),
            _ => self.entry(id).or(match id {
                1072788 => Some("Weight: ~1~ stone"),
                1072789 => Some("Weight: ~1~ stones"),
                1050044 => Some("~1~ items, ~2~ stones"),
                1073841 => Some("Contents: ~1~/~2~ items, ~3~ stones"),
                1072241 => Some("Contents: ~1~/~2~ items, ~3~/~4~ stones"),
                _ => None,
            }),
        }
    }

    pub fn format(&self, id: u32, arguments: &str) -> Option<String> {
        let mut template = self.lookup(id)?;
        let mut result = String::new();
        let args: Vec<_> = arguments.split('\t').collect();
        // Substitute only tokens from the template. User text is never a template.
        while let Some((before, tail)) = template.split_once('~') {
            let Some((token, after)) = tail.split_once('~') else {
                break;
            };
            let index = token
                .split('_')
                .next()?
                .parse::<usize>()
                .ok()?
                .checked_sub(1)?;
            let arg = args.get(index).copied().unwrap_or_default();
            let text = arg
                .strip_prefix('#')
                .and_then(|v| v.parse().ok())
                .and_then(|id| self.lookup(id))
                .unwrap_or(arg);
            if result.len() + before.len() + text.len() > 4096 {
                return None;
            }
            result.push_str(before);
            result.push_str(text);
            template = after;
        }
        result.push_str(template);
        let text = result.trim();
        (!text.is_empty() && text.len() <= 4096).then(|| text.to_owned())
    }
}

fn write_cache(path: &Path, checksum: [u8; 4], bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(&checksum)?;
    file.write_all(&crc32fast::hash(bytes).to_le_bytes())?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}

// UO stores a move-to-front stream followed by a frequency-ordered inverse
// transform. Bound every bucket by the input before trusting its counts.
fn decompress(input: &[u8]) -> Option<Vec<u8>> {
    let mut alphabet: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut data = input.to_vec();
    for rank in &mut data {
        let index = *rank as usize;
        if index != 0 {
            let byte = alphabet[index];
            alphabet.copy_within(..index, 1);
            alphabet[0] = byte;
        }
        *rank = alphabet[0];
    }

    let (header, ranks) = data.split_at_checked(1024)?;
    let (words, _) = header.as_chunks::<4>();
    let mut counts = [0usize; 256];
    for (count, &word) in counts.iter_mut().zip(words) {
        *count = u32::from_le_bytes(word) as usize;
    }
    let mut order: [usize; 256] = std::array::from_fn(|i| i);
    order.sort_by_key(|&i| Reverse(counts[i]));
    let mut active = vec![None; counts.iter().filter(|&&n| n != 0).count()];
    let mut buckets = [&[][..]; 256];
    let mut size = 0usize;
    for symbol in order {
        if counts[symbol] == 0 {
            break;
        }
        let end = size.checked_add(counts[symbol])?;
        let (&start, rest) = ranks.get(size..end)?.split_first()?;
        buckets[symbol] = rest;
        size = end;
        let slot = active.get_mut(start as usize)?;
        if slot.replace(symbol as u8).is_some() {
            return None;
        }
    }

    // The initial ranks form a permutation. Once checked, move only the
    // intervening bytes and retire exhausted symbols by advancing the slice.
    let mut symbols = active.into_iter().collect::<Option<Vec<_>>>()?;
    let mut active = symbols.as_mut_slice();
    let mut output = Vec::with_capacity(size);
    while !active.is_empty() {
        let symbol = active[0];
        output.push(symbol);
        let bucket = &mut buckets[symbol as usize];
        if bucket.is_empty() {
            active = &mut active[1..];
            continue;
        }
        let rank = bucket[0] as usize;
        *bucket = &bucket[1..];
        if rank >= active.len() {
            return None;
        }
        if rank != 0 {
            active.copy_within(1..=rank, 0);
            active[rank] = symbol;
        }
    }
    (output.len() == size).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(table: Vec<u8>) -> Vec<u8> {
        let mut alphabet: Vec<u8> = (0..=255).collect();
        let mut encoded = Vec::new();
        for symbol in table {
            let rank = alphabet.iter().position(|&s| s == symbol).unwrap();
            encoded.push(rank as u8);
            alphabet[..=rank].rotate_right(1);
        }
        encoded
    }

    fn compressed_letter(letter: u8) -> Vec<u8> {
        // Six header zeros, ID 1, flag 0, length 1, then the letter.
        let mut table = vec![0u8; 1024];
        table[0] = 11;
        table[4] = 2;
        table[usize::from(letter) * 4] = 1;
        table.extend([0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 2]);
        let mut source = vec![0, 0, 0, 0x8E];
        source.extend(encode(table));
        source
    }

    #[test]
    fn cache_tracks_same_size_updates_and_recovers_from_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cliloc.cache");
        let load = |letter| {
            let source = compressed_letter(letter);
            let table = Cliloc::read(&source, Some(&path)).unwrap();
            assert_eq!(table.entry(1), Some(if letter == b'A' { "A" } else { "B" }));
        };
        load(b'A');
        let original = std::fs::read(&path).unwrap();
        load(b'A');
        load(b'B');
        let mut corrupted = std::fs::read(&path).unwrap();
        assert_ne!(original, corrupted);
        *corrupted.last_mut().unwrap() = b'Z';
        std::fs::write(&path, corrupted).unwrap();
        load(b'B');
        std::fs::write(&path, [0; 3]).unwrap();
        load(b'A');
        assert_eq!(std::fs::read(&path).unwrap(), original);

        let unavailable = path.join("not-a-directory");
        let table = Cliloc::read(&compressed_letter(b'B'), Some(&unavailable)).unwrap();
        assert_eq!(table.entry(1), Some("B"));
    }

    #[test]
    fn plain_custom_table_preserves_last_nonempty_value_and_lossy_utf8() {
        let mut bytes = vec![0; 6];
        for (id, value) in [
            (7u32, "old".as_bytes()),
            (1, b"one"),
            (7, b"A\xFF"),
            (7, b""),
        ] {
            bytes.extend(id.to_le_bytes());
            bytes.push(0);
            bytes.extend((value.len() as u16).to_le_bytes());
            bytes.extend(value);
        }
        let table = Cliloc::read(&bytes, None).unwrap();
        assert_eq!(table.entry(0), None);
        assert_eq!(table.entry(1), Some("one"));
        assert_eq!(table.entry(6), None);
        assert_eq!(table.entry(7), Some("A\u{fffd}"));
        assert_eq!(table.entry(8), None);
        bytes.pop();
        assert!(Cliloc::read(&bytes, None).is_none());
    }

    #[test]
    fn empty_arguments_keep_their_placeholder_positions() {
        let template = "first=[~1~], second=[~2~], third=[~3~]";
        let cliloc = Cliloc {
            text: template.to_owned(),
            entries: vec![(1234, 0..template.len())],
        };
        for (args, expected) in [
            ("\tScout", "first=[], second=[Scout], third=[]"),
            ("\t\tScout", "first=[], second=[], third=[Scout]"),
            ("Scout\t\tSmith", "first=[Scout], second=[], third=[Smith]"),
        ] {
            assert_eq!(cliloc.format(1234, args).as_deref(), Some(expected));
        }
    }

    #[test]
    fn compressed_ranks_and_invalid_buckets() {
        // A occurs twice, B once. First rank selects A, second swaps it with B.
        let mut table = vec![0u8; 1024];
        table[65 * 4] = 2;
        table[66 * 4] = 1;
        table.extend([0, 1, 1]);
        let mut encoded = encode(table);
        assert_eq!(decompress(&encoded).unwrap(), b"ABA");
        assert!(decompress(&encoded[..1026]).is_none());
        encoded[1025] = 255;
        assert!(decompress(&encoded).is_none());
    }
}
