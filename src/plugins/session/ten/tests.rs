use super::*;
use std::io::Cursor;

fn record(time: u64, data: &[u8]) -> Record<'_> {
    Record {
        elapsed_ms: time,
        stream: 7,
        tag: 21,
        data,
    }
}

fn file() -> Vec<u8> {
    let mut out = Writer::new(Vec::new(), 1234).unwrap();
    for (i, t) in [0, 9999, 10000, 10000, 3600000].into_iter().enumerate() {
        assert_eq!(out.push(record(t, &[i as u8])).unwrap(), i as u64);
    }
    out.finish().unwrap()
}

#[test]
fn ten_round_trip_and_seek() {
    let mut reader = Reader::open(Cursor::new(file())).unwrap();
    assert_eq!(reader.started_ms(), 1234);
    assert!(!reader.recovered());
    assert_eq!(reader.index().len(), 3);
    assert_eq!(blocks_in(reader.index(), 9999..10001), 0..2);
    assert_eq!(blocks_in(reader.index(), 10001..3600000), 2..2);
    assert_eq!(blocks_in(reader.index(), 10000..10001), 1..2);
    assert_eq!(reader.index()[1].first_record, 2);
    let b = reader.read_block(1).unwrap();
    assert_eq!(
        b.records().collect::<Vec<_>>(),
        [record(10000, &[2]), record(10000, &[3])]
    );
    assert!(reader.read_block(3).is_err());
    assert_eq!(reader.read_block(0).unwrap().records().len(), 2);
}

#[test]
fn ten_empty_and_large_records() {
    let empty = Writer::new(Vec::new(), 0).unwrap().finish().unwrap();
    assert!(Reader::open(Cursor::new(empty)).unwrap().index().is_empty());
    let mut out = Writer::new(Vec::new(), 123).unwrap();
    out.push(record(1, &[])).unwrap();
    assert!(out.push(record(0, &[])).is_err());
    let big = vec![42; 2 * 1024 * 1024];
    out.push(record(2, &big)).unwrap();
    let mut r = Reader::open(Cursor::new(out.finish().unwrap())).unwrap();
    assert_eq!(r.index().len(), 2);
    assert_eq!(
        r.read_block(1).unwrap().records().next().unwrap(),
        record(2, &big)
    );
}

#[test]
fn ten_partial_tail_keeps_only_complete_blocks() {
    let data = file();
    let r = Reader::open(Cursor::new(&data)).unwrap();
    let end = r.index()[2].offset as usize;
    for len in [end, end + 4, end + BLOCK_HEADER + 1, data.len() - 1] {
        let mut partial = Reader::open(Cursor::new(&data[..len])).unwrap();
        assert!(partial.recovered());
        assert_eq!(
            partial.index().len(),
            if len == data.len() - 1 { 3 } else { 2 }
        );
        assert_eq!(partial.read_block(1).unwrap().records().len(), 2);
    }
}

#[test]
fn ten_rejects_bad_headers_indexes_and_payloads() {
    let original = file();
    for i in [0, 4, original.len() - 13, original.len() - 9] {
        let mut damaged = original.clone();
        damaged[i] ^= 0x40;
        assert!(Reader::open(Cursor::new(damaged)).is_err());
    }
    for i in [0, 8, 12, 16, BLOCK_HEADER] {
        let mut damaged = original.clone();
        damaged[HEADER_SIZE as usize + i] ^= 0x40;
        let mut r = Reader::open(Cursor::new(damaged)).unwrap();
        assert!(r.read_block(0).is_err());
    }
}

#[test]
fn ten_snapshot_excludes_later_records() {
    let mut w = Writer::new(Vec::new(), 1).unwrap();
    w.push(record(2, b"old")).unwrap();
    let cp = w.checkpoint().unwrap();
    w.push(record(3, b"new")).unwrap();
    let full = w.finish().unwrap();
    let mut snapshot = vec![];
    cp.copy_to(full.as_slice(), &mut snapshot).unwrap();
    let mut r = Reader::open(Cursor::new(snapshot)).unwrap();
    assert!(!r.recovered());
    assert_eq!(r.index().len(), 1);
    assert_eq!(
        r.read_block(0).unwrap().records().next().unwrap(),
        record(2, b"old")
    );
    assert_eq!(Reader::open(Cursor::new(full)).unwrap().index().len(), 2);
}
