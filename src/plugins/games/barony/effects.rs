use binrw::BinRead;
use serde::Serialize;

use super::decode::Decode;
use super::fields::{HexTail, span};
use super::frame;
use super::opcodes::Opcode;
use crate::client::prelude::*;

pub(super) struct EffectProcessor;

impl Processor for EffectProcessor {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let Some(tag) = frame::tag(opcode) else {
            return Ok(vec![]);
        };
        let decode = Decode(match tag {
            Opcode::EFFE => |p| EntityEffects::unpack(p).map(drop),
            Opcode::UPEF => |p| PlayerEffects::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct EntityEffects {
    uid: u32,
    active_effects: Mask,
    strength_count: u8,
    #[br(args(strength_count))]
    #[serde(flatten)]
    strengths: Strengths,
}

// The second UPEF mask marks effects about to expire. No timers are sent.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct PlayerEffects {
    active_effects: Mask,
    low_duration_effects: Mask,
    strength_count: u8,
    #[br(args(strength_count))]
    #[serde(flatten)]
    strengths: Strengths,
}

// v5.0.2 stat.hpp defines 160 effects, least significant bit first in each byte.
const EFFECTS: usize = 160;

#[derive(BinRead)]
struct Mask([u8; EFFECTS / 8]);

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
    effect: u8,
    strength: u8,
}

#[derive(Serialize)]
struct Strengths {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    effect_strengths: Vec<Strength>,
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
        // and expose any unmatched byte rather than discarding the effect masks.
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
