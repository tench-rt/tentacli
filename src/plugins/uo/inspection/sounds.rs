//! Classic sound records begin with a fixed-width file name. Read only the
//! index and name headers. Audio data is not needed for packet inspection.
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;

use binrw::BinRead;
use flate2::read::ZlibDecoder;

const NAME_SIZE: usize = 40;
const MAX_ENTRIES: usize = 1 << 16;

#[derive(Default)]
pub(super) struct Archives {
    pub uop: Option<PathBuf>,
    pub index: Option<PathBuf>,
    pub mul: Option<PathBuf>,
    pub aliases: Option<PathBuf>,
}

type Names = HashMap<u16, String>;

impl Archives {
    pub fn load(self) -> Names {
        let mut names = Names::new();
        if let Some(path) = self.uop.and_then(|path| File::open(path).ok()) {
            let _ = read_uop(path, &mut names);
        }
        if names.is_empty()
            && let (Some(index), Some(mul)) = (self.index, self.mul)
            && let (Ok(index), Ok(mul)) = (File::open(index), File::open(mul))
        {
            read_mul(index, mul, &mut names);
        }
        if let Some(bytes) = self
            .aliases
            .and_then(|path| super::catalog::read(&path, 1 << 20))
        {
            for line in String::from_utf8_lossy(&bytes).lines() {
                let Some((id, group)) = line.split_once('{') else {
                    continue;
                };
                let Some((group, _)) = group.split_once('}') else {
                    continue;
                };
                let Ok(id) = id.trim().parse::<u16>() else {
                    continue;
                };
                if !names.contains_key(&id)
                    && let Some(name) = group
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter_map(|s| s.parse::<u16>().ok())
                        .find_map(|other| names.get(&other))
                {
                    names.insert(id, name.clone());
                }
            }
        }
        names
    }
}

fn read_name(mut reader: impl Read) -> Option<String> {
    let mut bytes = [0; NAME_SIZE];
    reader.read_exact(&mut bytes).ok()?;
    let name = std::str::from_utf8(bytes.split(|b| *b == 0).next()?)
        .ok()?
        .trim();
    (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

fn read_mul(index: File, mut data: File, names: &mut Names) {
    let mut index = BufReader::new(index);
    for id in 0..=u16::MAX {
        let Ok([offset, length, _]) = <[u32; 3]>::read_le(&mut index) else {
            break;
        };
        if offset != u32::MAX
            && length >= NAME_SIZE as u32
            && data.seek(SeekFrom::Start(offset.into())).is_ok()
            && let Some(name) = read_name(&data)
        {
            names.insert(id, name);
        }
    }
}

#[derive(BinRead)]
#[br(little)]
struct Entry {
    offset: u64,
    header: u32,
    stored: u32,
    length: u32,
    key: u64,
    #[br(pad_before = 4)]
    compression: u16,
}

impl Entry {
    fn name(&self, file: &mut File) -> Option<String> {
        if self.length < NAME_SIZE as u32 {
            return None;
        }
        let start = self.offset.checked_add(u64::from(self.header))?;
        file.seek(SeekFrom::Start(start)).ok()?;
        match self.compression {
            0 => read_name(file),
            1 => read_name(ZlibDecoder::new(file.take(self.stored.into()))),
            _ => None,
        }
    }
}

fn read_uop(mut file: File, names: &mut Names) -> anyhow::Result<()> {
    let mut index = BufReader::new(&file);
    anyhow::ensure!(
        <[u8; 4]>::read_le(&mut index)? == *b"MYP\0",
        "Invalid UOP signature"
    );
    index.seek(SeekFrom::Start(12))?;
    let mut block = u64::read_le(&mut index)?;
    let mut visited = HashSet::new();
    let mut entries = HashMap::new();
    let mut remaining = MAX_ENTRIES;
    while block != 0 {
        anyhow::ensure!(
            visited.insert(block) && visited.len() <= MAX_ENTRIES,
            "Invalid UOP block chain"
        );
        index.seek(SeekFrom::Start(block))?;
        let count = u32::read_le(&mut index)? as usize;
        anyhow::ensure!(count <= remaining, "Too many sound entries");
        remaining -= count;
        block = u64::read_le(&mut index)?;
        for _ in 0..count {
            let entry = Entry::read(&mut index)?;
            if entry.offset != 0 {
                entries.insert(entry.key, entry);
            }
        }
    }
    drop(index);
    // UOP entries are keyed by file path, not by their position in the index.
    for id in 0..=u16::MAX {
        if entries.is_empty() {
            break;
        }
        if let Some(entry) = entries.remove(&sound_key(id))
            && let Some(name) = entry.name(&mut file)
        {
            names.insert(id, name);
        }
    }
    Ok(())
}

// The UOP directory uses the two 32-bit outputs of Jenkins' lookup3.
fn sound_key(id: u16) -> u64 {
    let path = format!("build/soundlegacymul/{id:08}.dat");
    let seed = 0xdead_beefu32.wrapping_add(path.len() as u32);
    let (mut a, mut b, mut c) = (seed, seed, seed);
    let mut chunks = path.as_bytes().chunks(12).peekable();
    while let Some(chunk) = chunks.next() {
        let mut words = [0u32; 3];
        for (i, &byte) in chunk.iter().enumerate() {
            words[i / 4] |= u32::from(byte) << (8 * (i % 4));
        }
        a = a.wrapping_add(words[0]);
        b = b.wrapping_add(words[1]);
        c = c.wrapping_add(words[2]);
        if chunks.peek().is_none() {
            break;
        }
        for shift in [4, 6, 8, 16, 19, 4] {
            a = a.wrapping_sub(c) ^ c.rotate_left(shift);
            c = c.wrapping_add(b);
            (a, b, c) = (b, c, a);
        }
    }
    for shift in [14, 11, 25, 16, 4, 14, 24] {
        c = (c ^ b).wrapping_sub(b.rotate_left(shift));
        (a, b, c) = (b, c, a);
    }
    (u64::from(a) << 32) | u64::from(b)
}
