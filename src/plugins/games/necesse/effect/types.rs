use super::super::{catalog, decode::Decoder};
use anyhow::Result;

// In the 1.4.1 vanilla buff registry, these passive effects omit the
// duration list entirely. Each active stack has its own time remaining.

pub(in super::super) fn buff(d: &mut Decoder<'_>) -> Result<()> {
    let kind = d.registry("buff", catalog::BUFF)?;
    d.u16("stacks")?;
    if !matches!(kind,2|53|137..=321|334|336..=340|346|381|393..=395|414|415|431|432) {
        let n = d.u16("duration_count")?;
        d.values("remaining_ms", n.into(), |d, k| d.i32(k).map(|_| ()))?;
    }
    d.blob("attributes_bytes")
}

pub(in super::super) fn all(d: &mut Decoder<'_>) -> Result<()> {
    let n = d.u16("count")?;
    d.list("buffs", n.into(), |d, _| buff(d))
}
