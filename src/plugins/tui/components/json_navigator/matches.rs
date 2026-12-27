use std::ops::Range;

use super::cursor::{JsonCursor, ValueSpan};
use crate::client::{ObjectSource, Packet};

/// Coordinates for the selected packet only. A JSON match may have no wire
/// range, e.g. a computed field supplied by a processor.
#[derive(Default)]
pub struct Matches {
    pub fields: Vec<Range<usize>>,
    pub records: Vec<Range<usize>>,
    pub bytes: Vec<Range<usize>>,
    pub first_line: Option<usize>,
}

impl Matches {
    pub fn contains(&self, span: ValueSpan) -> bool {
        self.records
            .iter()
            .chain(&self.fields)
            .any(|range| range.start <= span.offset && span.offset + span.size <= range.end)
    }

    pub fn new(cursor: &JsonCursor, packet: &Packet, source: ObjectSource, id: u64) -> Self {
        let mut matches = Self::default();
        let json = &cursor.formatted;
        let decimal = id.to_string();
        for (path, span) in &cursor.spans {
            let range = span.offset..span.offset + span.size;
            let alias = path.ends_with("_hex");
            if (!alias && json[range.clone()] != decimal)
                || source.selected_id(&cursor.origin, path) != Some(id)
            {
                continue;
            }

            let mut start = range.start;
            if path
                .rsplit('/')
                .next()
                .is_some_and(|key| key.parse::<usize>().is_err())
            {
                // Include the key, but never a sibling in a compact array of IDs.
                let line = json[..start].rsplit('\n').next().unwrap_or_default();
                if !alias {
                    start -= line.trim_start().len();
                }
                if let Some((parent, _)) = path.rsplit_once('/')
                    && let Some(record) = cursor.spans.get(parent)
                {
                    matches
                        .records
                        .push(record.offset..record.offset + record.size);
                }
            }
            matches.fields.push(start..range.end);
            if let Some(bytes) = packet.metadata.offsets_info.get(path)
                && bytes.size > 0
                && let Some(end) = bytes.offset.checked_add(bytes.size)
                && end <= packet.content.body.len()
            {
                matches.bytes.push(bytes.offset..end);
            }
        }
        matches.fields.sort_unstable_by_key(|r| r.start);
        matches.records.sort_unstable_by_key(|r| r.start);
        matches.records.dedup();
        matches.bytes.sort_unstable_by_key(|r| r.start);
        matches.bytes.dedup();
        if let Some(first) = matches.fields.first() {
            matches.first_line = Some(json[..first.start].bytes().filter(|&b| b == b'\n').count());
        }
        matches
    }
}
