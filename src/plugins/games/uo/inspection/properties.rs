//! Property arguments are tab-separated UTF-16 strings. Keep the original
//! byte positions even when a known template gives the values field names.
use serde_json::{Map, Value};

use super::View;
use crate::client::MetadataValue;

pub(super) fn annotate(row: &mut View) {
    row.translate("localized_text_id", "text", "arguments");
    let Some(raw) = row.text("arguments") else {
        return;
    };
    let path = format!("{}arguments", row.prefix);
    let Some(span) = row.offsets.get(&path) else {
        return;
    };
    let mut offset = span.offset;
    let mut values = Vec::new();
    if !raw.is_empty() {
        for arg in raw.split('\t') {
            let size = 2 * arg.encode_utf16().count();
            values.push((arg.to_owned(), MetadataValue { offset, size }));
            offset += size + 2;
        }
    }

    // Only the standard numeric property templates have a fixed schema.
    // Custom strings, name prefixes and untranslated IDs remain positional.
    let keys: &[&str] = match row.number("localized_text_id") {
        Some(1072788 | 1072789) => &["weight_stones"],
        Some(1050044) => &["items", "weight_stones"],
        Some(1073841) => &["items", "max_items", "weight_stones"],
        Some(1072241) => &["items", "max_items", "weight_stones", "max_weight_stones"],
        _ => &[],
    };
    if !keys.is_empty()
        && keys.len() == values.len()
        && let Ok(numbers) = values
            .iter()
            .map(|(value, _)| value.parse::<u32>())
            .collect::<Result<Vec<_>, _>>()
    {
        let mut arguments = Map::new();
        for ((key, number), (_, span)) in keys.iter().zip(numbers).zip(values) {
            arguments.insert((*key).to_owned(), number.into());
            row.offsets.insert(format!("{path}/{key}"), span);
        }
        row.fields["arguments"] = Value::Object(arguments);
    } else {
        let mut arguments = Vec::with_capacity(values.len());
        for (index, (arg, span)) in values.into_iter().enumerate() {
            arguments.push(Value::String(arg));
            row.offsets.insert(format!("{path}/{index}"), span);
        }
        row.fields["arguments"] = Value::Array(arguments);
    }
}
