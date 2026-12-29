use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::barony::fields::{HexTail, span};

// v5.0.2 stat.hpp defines 160 effects, least significant bit first in each byte.
const EFFECTS: usize = 160;

#[derive(BinRead)]
pub(super) struct Mask([u8; EFFECTS / 8]);

impl Serialize for Mask {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq((0..EFFECTS).filter(|i| self.0[i / 8] & (1 << (i % 8)) != 0))
    }
}

impl CalculateMetadata for Mask {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        span(ctx, self.0.len())
    }
}

#[derive(Serialize)]
struct Strength {
    // Index in the same stat.hpp table as the active-effect bit mask.
    effect: u8,
    // Magnitude for this effect. Duration is tracked separately.
    strength: u8,
}

#[derive(Serialize)]
pub(super) struct Strengths {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    effect_strengths: Vec<Strength>,
    // Local diagnostic for a frame that advertised more pairs than arrived.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    truncated_strengths: bool,
    #[serde(skip_serializing_if = "HexTail::is_empty")]
    payload_hex: HexTail,
}

impl BinRead for Strengths {
    type Args<'a> = (u8,);

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        _: binrw::Endian,
        (count,): (u8,),
    ) -> binrw::BinResult<Self> {
        // The extension is optional on truncated captures. Keep complete pairs
        // and expose any unmatched byte alongside the decoded effect masks.
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        let (pairs, _) = bytes.as_chunks::<2>();
        let len = usize::from(count).min(pairs.len());
        let effect_strengths = pairs[..len]
            .iter()
            .map(|&[effect, strength]| Strength { effect, strength })
            .collect();
        Ok(Self {
            effect_strengths,
            truncated_strengths: usize::from(count) > len,
            payload_hex: HexTail(bytes.split_off(len * 2)),
        })
    }
}

impl CalculateMetadata for Strengths {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        // #[serde(flatten)] exposes both ranges next to the masks.
        ctx.current_key = "effect_strengths".into();
        span(ctx, self.effect_strengths.len() * 2);
        ctx.current_key = "payload_hex".into();
        self.payload_hex.calculate(ctx)
    }
}
