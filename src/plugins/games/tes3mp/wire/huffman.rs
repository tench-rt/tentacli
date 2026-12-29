//! CrabNet's default RakString codebook (language 0).

use std::{cmp::Reverse, collections::BinaryHeap, sync::LazyLock};

use super::{Bits, Writer};
use anyhow::{Result, ensure};

// Protocol frequencies for octets 0..=126, from StringCompressor.cpp.
// Unlisted octets, including UTF-8 continuation bytes, use weight one.
const WEIGHTS: &[u32] = &[
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 722, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 11084, 58, 63, 1, 0, 31, 0, 317, 64, 64, 44, 0, 695, 62, 980, 266, 69, 67, 56, 7, 73, 3, 14,
    2, 69, 1, 167, 9, 1, 2, 25, 94, 0, 195, 139, 34, 96, 48, 103, 56, 125, 653, 21, 5, 23, 64, 85,
    44, 34, 7, 92, 76, 147, 12, 14, 57, 15, 39, 15, 1, 1, 1, 2, 3, 0, 3611, 845, 1077, 1884, 5870,
    841, 1057, 2501, 3212, 164, 531, 2019, 1330, 3056, 4037, 848, 47, 2586, 2919, 4771, 1707, 535,
    1106, 152, 1243, 100, 0, 2, 0, 10,
];

struct Tree {
    children: Vec<[usize; 2]>,
    codes: [(u32, usize); 256],
}

static TREE: LazyLock<Tree> = LazyLock::new(|| {
    // DS_HuffmanEncodingTree inserts a new node *before* existing equal
    // weights. The larger node index therefore wins ties in this heap.
    let mut queue = BinaryHeap::new();
    for byte in 0..256 {
        let weight = WEIGHTS.get(byte).copied().unwrap_or(1).max(1);
        queue.push((Reverse(weight), byte));
    }
    let mut children = Vec::with_capacity(255);
    while queue.len() > 1 {
        let (Reverse(a), left) = queue.pop().unwrap();
        let (Reverse(b), right) = queue.pop().unwrap();
        queue.push((Reverse(a + b), 256 + children.len()));
        children.push([left, right]);
    }
    let mut codes = [(0, 0); 256];
    let mut stack = vec![(ROOT, 0, 0)];
    while let Some((index, bits, len)) = stack.pop() {
        if index < 256 {
            codes[index] = (bits, len);
        } else {
            let [l, r] = children[index - 256];
            stack.push((l, bits << 1, len + 1));
            stack.push((r, (bits << 1) | 1, len + 1));
        }
    }
    Tree { children, codes }
});

// The leaves are 0..256 and there are 255 internal nodes.
const ROOT: usize = 510;

pub(super) fn read(input: &mut Bits<'_>) -> Result<String> {
    let n = u32::from_be_bytes(input.compressed()?) as usize;
    ensure!(
        n <= input.left() && n.is_multiple_of(8),
        "Invalid CrabNet string bit length {n}"
    );
    let tree = &*TREE;
    let mut node = ROOT;
    let mut bytes = Vec::new();
    for _ in 0..n {
        node = tree.children[node - 256][input.read(1)? as usize];
        if node < 256 {
            // BasePacket::RW bounds strings at 64 KiB.
            ensure!(bytes.len() < 65536, "TES3MP string exceeds 64 KiB");
            bytes.push(node as u8);
            node = ROOT;
        }
    }
    // A final incomplete code is the encoder's padding.
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn write(out: &mut Writer, text: &str) {
    let codes = &TREE.codes;
    let n: usize = text.bytes().map(|b| codes[b as usize].1).sum();
    let padded = n.next_multiple_of(8);
    out.compressed(&(padded as u32).to_be_bytes());
    for byte in text.bytes() {
        let (code, len) = codes[byte as usize];
        out.push(code as u64, len);
    }
    if padded > n {
        // EncodeArray pads with a prefix too short to emit another byte.
        let pad = padded - n;
        let &(code, len) = codes.iter().find(|(_, len)| *len > pad).unwrap();
        out.push(u64::from(code >> (len - pad)), pad);
    }
}
