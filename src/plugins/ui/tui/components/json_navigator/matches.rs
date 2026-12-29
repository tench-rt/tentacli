use std::ops::Range;

use super::cursor::{JsonCursor, ValueSpan};
use crate::client::{ObjectSource, Packet};

/// Coordinates for the selected packet only. A JSON match may have no wire
/// range, e.g. a computed field supplied by a processor.
#[derive(Default)]
pub struct Matches {
    pub fields: Vec<Range<usize>>,
    pub records: Vec<Range<usize>>,
    pub filter_bits: Vec<Range<usize>>,
    pub event_bits: Option<Range<usize>>,
    pub first_line: Option<usize>,
}

impl Matches {
    pub fn contains(&self, span: ValueSpan) -> bool {
        self.records
            .iter()
            .chain(&self.fields)
            .any(|range| range.start <= span.offset && span.offset + span.size <= range.end)
    }

    pub fn new(
        cursor: &JsonCursor,
        packet: &Packet,
        filter: Option<(ObjectSource, u64)>,
        activity: Option<&str>,
    ) -> Self {
        let mut matches = Self::default();
        let json = &cursor.formatted;
        let decimal = filter.map(|(_, id)| id.to_string());
        for (path, span) in &cursor.spans {
            let range = span.offset..span.offset + span.size;
            let alias = path.ends_with("_hex");
            let focused = activity == Some(path.as_str());
            let matched = filter.is_some_and(|(source, id)| {
                (alias || Some(&json[range.clone()]) == decimal.as_deref())
                    && source.selected_id(&cursor.origin, path) == Some(id)
            });
            if !focused && !matched {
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
            if focused {
                matches.first_line = Some(json[..start].bytes().filter(|&b| b == b'\n').count());
            }
            matches.fields.push(start..range.end);
            if let Some(bits) = packet.field_bits(path) {
                if focused {
                    matches.event_bits = Some(bits.clone());
                }
                if matched {
                    matches.filter_bits.push(bits);
                }
            }
        }
        matches.fields.sort_unstable_by_key(|r| r.start);
        matches.records.sort_unstable_by_key(|r| r.start);
        matches.records.dedup();
        matches
            .filter_bits
            .sort_unstable_by_key(|r| (r.start, r.end));
        matches.filter_bits.dedup();
        if matches.first_line.is_none()
            && let Some(first) = matches.fields.first()
        {
            matches.first_line = Some(json[..first.start].bytes().filter(|&b| b == b'\n').count());
        }
        matches
    }
}
