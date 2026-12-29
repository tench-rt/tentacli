use super::super::{
    state::{Fields, State},
    stream::Stream,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};

// ReHLDS engine/delta.h. The high bit selects sign-magnitude decoding.
// The other bits describe one mutually exclusive Delta::ParseDelta type.
const SIGNED: u32 = 1 << 31;
const BYTE: u32 = 1;
const SHORT: u32 = 2;
const FLOAT: u32 = 4;
const INTEGER: u32 = 8;
const ANGLE: u32 = 16;
const TIME_8: u32 = 32;
const TIME_BIG: u32 = 64;
const STRING: u32 = 128;

#[derive(Clone, Default, Serialize)]
pub struct Field {
    pub flags: u32,
    pub name: String,
    pub offset: u16,
    pub size: u8,
    pub width: usize,
    pub pre: f64,
    pub post: f64,
}

impl Field {
    pub fn validate(&self) -> Result<()> {
        let kind = self.flags & !SIGNED;
        ensure!(
            matches!(
                kind,
                BYTE | SHORT | FLOAT | INTEGER | ANGLE | TIME_8 | TIME_BIG | STRING
            ),
            "Unsupported delta type {kind}"
        );
        ensure!(
            !self.name.is_empty() && self.name.len() <= 32 && !self.name.contains(['/', '~']),
            "Invalid delta field name"
        );
        ensure!(
            kind == STRING || (1..=32).contains(&self.width),
            "Invalid bit width for {}",
            self.name
        );
        ensure!(
            matches!(kind, STRING | ANGLE | TIME_8) || self.pre > 0.0,
            "Invalid multiplier for {}",
            self.name
        );
        Ok(())
    }

    fn decode(&self, d: &mut Stream, path: &str, time: f32) -> Result<Value> {
        let start = d.bit;
        let kind = self.flags & !SIGNED;
        let value = match kind {
            STRING => return Ok(json!(d.string(path)?)),
            // Unsigned fractions of a revolution in degrees. For angles[1]
            // this is yaw about Z, the vertical map axis.
            ANGLE => json!(f64::from(d.take(self.width)?) * 360.0 / (1u64 << self.width) as f64),
            // Both timestamps are signed distances back from svc_time in seconds.
            TIME_8 => json!(f64::from(time) - f64::from(d.signed(8)?) / 100.0),
            TIME_BIG => json!(f64::from(time) - f64::from(d.signed(self.width)?) / self.pre),
            _ => {
                let raw = if self.flags & SIGNED != 0 {
                    f64::from(d.signed(self.width)?)
                } else {
                    f64::from(d.take(self.width)?)
                };
                let scaled = raw / self.pre * self.post;
                if kind == FLOAT {
                    json!(scaled)
                } else {
                    json!(scaled as i64)
                }
            }
        };
        d.mark(path, start);
        Ok(value)
    }
}

pub(super) fn mask(d: &mut Stream, path: &str, count: usize) -> Result<u64> {
    // Three bits count mask bytes, allowing at most 56 fields per table.
    let bytes = d.take(3)? as usize;
    let mut mask = 0u64;
    for i in 0..bytes {
        mask |= u64::from(d.take(8)?) << (8 * i);
    }
    ensure!(mask >> count == 0, "Delta mask outside {path}");
    Ok(mask)
}

// Return only transmitted fields. Inherited values are merged into the
// object snapshot separately, so they never acquire fictitious hex ranges.
pub fn read_delta(d: &mut Stream, s: &State, table: &str, path: &str) -> Result<Fields> {
    let fields = s
        .descriptions
        .get(table)
        .with_context(|| format!("Missing delta table {table}"))?;
    let mut changed = mask(d, path, fields.len())?;
    let mut updates = Fields::new();
    while changed != 0 {
        let index = changed.trailing_zeros() as usize;
        changed &= changed - 1;
        let field = &fields[index];
        let value = field.decode(d, &format!("{path}/{}", field.name), s.time)?;
        updates.insert(field.name.clone(), value);
    }
    Ok(updates)
}
