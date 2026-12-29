use serde_json::Value;

use super::CtxMap;

/// A lightweight row for the live object list. IDs are local to the processor's label.
#[derive(Clone)]
pub struct ObjectRow {
    pub id: u64,
    pub kind: &'static str,
    pub name: String,
    pub position: Option<[f32; 3]>,
}

#[cfg(feature = "tui")]
mod history;
#[cfg(feature = "tui")]
pub(crate) use history::PacketObjects;

/// Read-only access to the processor's existing world state. Only pinned IDs
/// need the full set of fields. A missing object has left the visible world.
#[derive(Clone, Copy)]
pub struct ObjectSource {
    pub list: fn(&CtxMap) -> Vec<ObjectRow>,
    pub inspect: fn(&CtxMap, u64) -> Option<Value>,
    /// Recognize references in decoded packets, including IDs in arrays.
    pub is_id: fn(&str, u64) -> bool,
    /// Map a decoded text field to the type name used in the live list.
    pub type_label: for<'a> fn(&str, &'a str) -> Option<&'a str>,
}

impl ObjectSource {
    /// Only the selected field identifies the target. An array element uses
    /// its parent field's role, e.g. blocks/1/guids/0.
    pub fn selected_id(&self, root: &Value, path: &str) -> Option<u64> {
        // A hexadecimal display alias is valid only alongside its numeric ID.
        let (path, alias) = match path.strip_suffix("_hex") {
            Some(base) => (base, Some(root.pointer(&format!("/{path}"))?.as_str()?)),
            None => (path, None),
        };
        let id = root.pointer(&format!("/{path}"))?.as_u64()?;
        if let Some(hex) = alias
            && u64::from_str_radix(hex.strip_prefix("0x")?, 16).ok()? != id
        {
            return None;
        }
        let field = path.rsplit('/').find(|key| key.parse::<usize>().is_err())?;
        (self.is_id)(field, id).then_some(id)
    }

    pub fn mentions(&self, value: &Value, id: u64) -> bool {
        self.visit(value, "", &mut |candidate| candidate == id)
    }

    fn visit(&self, value: &Value, field: &str, f: &mut impl FnMut(u64) -> bool) -> bool {
        match value {
            Value::Object(map) => map.iter().any(|(key, v)| self.visit(v, key, f)),
            Value::Array(values) => values.iter().any(|v| self.visit(v, field, f)),
            _ => value
                .as_u64()
                .is_some_and(|id| (self.is_id)(field, id) && f(id)),
        }
    }

    /// Distinct object IDs referenced by a decoded packet, including nested fields.
    pub fn references(&self, value: &Value) -> Vec<u64> {
        let mut ids = Vec::new();
        self.visit(value, "", &mut |id| {
            ids.push(id);
            false
        });
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}
