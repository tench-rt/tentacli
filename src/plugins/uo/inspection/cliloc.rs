//! Classic localized strings, including the compressed 7.0.104+ distribution.
use std::cmp::Reverse;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Cliloc(HashMap<u32, String>);

impl Cliloc {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let expanded;
        let data = if bytes.get(3) == Some(&0x8E) {
            expanded = decompress(bytes.get(4..)?)?;
            &expanded[..]
        } else {
            bytes
        };
        let mut rest = data.get(6..)?;
        let mut entries = HashMap::new();
        while !rest.is_empty() {
            let (header, content) = rest.split_at_checked(7)?;
            let id = u32::from_le_bytes(header[..4].try_into().ok()?);
            let len = u16::from_le_bytes([header[5], header[6]]) as usize;
            let (value, next) = content.split_at_checked(len)?;
            if !value.is_empty() {
                entries.insert(id, String::from_utf8_lossy(value).into_owned());
            }
            rest = next;
        }
        Some(Self(entries))
    }

    fn lookup(&self, id: u32) -> Option<&str> {
        match id {
            1042971 | 1070722 => Some("~1~"),
            1050039 => Some("~1~ ~2~"),
            1050045 => Some("~1~~2~~3~"),
            _ => self.0.get(&id).map(String::as_str).or(match id {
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

// UO stores a move-to-front stream followed by a frequency-ordered inverse
// transform. Bound every bucket by the input before trusting its counts.
fn decompress(input: &[u8]) -> Option<Vec<u8>> {
    let mut alphabet: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut data = Vec::with_capacity(input.len());
    for &rank in input {
        let index = rank as usize;
        let byte = alphabet[index];
        alphabet.copy_within(..index, 1);
        alphabet[0] = byte;
        data.push(byte);
    }

    let (header, ranks) = data.split_at_checked(1024)?;
    let mut counts = [0usize; 256];
    for (count, bytes) in counts.iter_mut().zip(header.chunks_exact(4)) {
        *count = u32::from_le_bytes(bytes.try_into().ok()?) as usize;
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

    let mut output = Vec::with_capacity(size);
    while let Some(&Some(symbol)) = active.first() {
        output.push(symbol);
        let bucket = &mut buckets[symbol as usize];
        if let Some((&rank, rest)) = bucket.split_first() {
            *bucket = rest;
            active.get_mut(..=rank as usize)?.rotate_left(1);
        } else {
            active.remove(0);
        }
    }
    (output.len() == size).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_arguments_keep_their_placeholder_positions() {
        let template = "first=[~1~], second=[~2~], third=[~3~]";
        let cliloc = Cliloc(HashMap::from([(1234, template.to_owned())]));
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
        let mut alphabet: Vec<u8> = (0..=255).collect();
        let mut encoded = Vec::new();
        for symbol in table {
            let rank = alphabet.iter().position(|&s| s == symbol).unwrap();
            encoded.push(rank as u8);
            alphabet[..=rank].rotate_right(1);
        }
        assert_eq!(decompress(&encoded).unwrap(), b"ABA");
        assert!(decompress(&encoded[..1026]).is_none());
        encoded[1025] = 255;
        assert!(decompress(&encoded).is_none());
    }
}
