use binrw::{BinRead, BinResult, BinWrite, Endian};
use bitflags::bitflags;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};

use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::realm::object::types::update_fields::{
    ContainerField, CorpseField, DynamicObjectField, FieldEnum, FieldValue, GameObjectField,
    ItemField, ObjectField, PlayerField, UnitField,
};
use bitflags_extras::BitflagExtras;

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct UpdateData {
    #[serde(skip)]
    pub blocks_amount: u8,
    #[serde(skip)]
    pub raw_indices: Vec<u32>,
    #[serde(skip_serializing_if = "ObjectTypeMask::is_empty")]
    pub object_type_mask: ObjectTypeMask,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub object_fields: BTreeMap<ObjectField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub unit_fields: BTreeMap<UnitField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub player_fields: BTreeMap<PlayerField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub item_fields: BTreeMap<ItemField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub container_fields: BTreeMap<ContainerField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub game_object_fields: BTreeMap<GameObjectField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dynamic_object_fields: BTreeMap<DynamicObjectField, FieldValue>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub corpse_fields: BTreeMap<CorpseField, FieldValue>,
}

impl UpdateData {
    #[inline]
    fn parse_value(option: &FieldValue) -> Vec<u32> {
        match option {
            FieldValue::Long(v) => {
                let hi = (v >> 32) as u32;
                let lo = (v & 0xFFFF_FFFF) as u32;
                vec![lo, hi]
            }

            FieldValue::LongArray(values) => {
                let mut out = Vec::new();
                for v in values.iter().flatten() {
                    let hi = (v >> 32) as u32;
                    let lo = (v & 0xFFFF_FFFF) as u32;
                    out.push(lo);
                    out.push(hi);
                }
                out
            }

            FieldValue::Integer(v) => vec![*v as u32],

            FieldValue::IntegerArray(vs) => vs.iter().filter_map(|v| v.map(|x| x as u32)).collect(),

            FieldValue::Bytes(v) => vec![*v],

            FieldValue::BytesArray(vs) => vs.iter().filter_map(|v| *v).collect(),

            FieldValue::Float(v) => vec![v.to_bits()],

            FieldValue::FloatArray(vs) => {
                vs.iter().filter_map(|v| v.map(|f| f.to_bits())).collect()
            }

            FieldValue::TwoShorts((a, b)) => {
                vec![((*a as u32) << 16) | *b as u32]
            }

            FieldValue::TwoShortsArray(vs) => vs
                .iter()
                .filter_map(|v| v.map(|(a, b)| ((a as u32) << 16) | b as u32))
                .collect(),

            _ => vec![],
        }
    }

    #[inline]
    fn build_blocks(
        update_blocks: &BTreeMap<u32, u32>,
        start: u32,
        end: u32,
    ) -> BTreeMap<u32, u32> {
        update_blocks
            .range(start..=end)
            .map(|(&k, &v)| (k, v))
            .collect()
    }

    #[inline]
    fn values_limit(&self) -> u32 {
        if self.object_type_mask.contains(ObjectTypeMask::PLAYER) {
            PlayerField::get_limit()
        } else if self.object_type_mask.contains(ObjectTypeMask::UNIT) {
            UnitField::get_limit()
        } else if self.object_type_mask.contains(ObjectTypeMask::ITEM) {
            ItemField::get_limit()
        } else if self.object_type_mask.contains(ObjectTypeMask::GAMEOBJECT) {
            GameObjectField::get_limit()
        } else if self
            .object_type_mask
            .contains(ObjectTypeMask::DYNAMICOBJECT)
        {
            DynamicObjectField::get_limit()
        } else if self.object_type_mask.contains(ObjectTypeMask::CORPSE) {
            CorpseField::get_limit()
        } else {
            ObjectField::get_limit()
        }
    }

    fn push_field_values<F: FieldEnum>(
        fields: &BTreeMap<F, FieldValue>,
        values_stream: &mut BTreeMap<u32, u32>,
    ) {
        for (field_key, field_value) in fields {
            let base_index = F::get_index(field_key);

            for (offset, value) in UpdateData::parse_value(field_value).into_iter().enumerate() {
                let global_slot_index = base_index + offset as u32;

                values_stream.insert(global_slot_index, value);
            }
        }
    }

    fn collect_update_fields(&self) -> (BTreeMap<u32, u32>, u32 /* values_limit */) {
        let mut values_stream: BTreeMap<u32, u32> = BTreeMap::new();

        Self::push_field_values(&self.object_fields, &mut values_stream);
        Self::push_field_values(&self.unit_fields, &mut values_stream);
        Self::push_field_values(&self.player_fields, &mut values_stream);
        Self::push_field_values(&self.item_fields, &mut values_stream);
        Self::push_field_values(&self.container_fields, &mut values_stream);
        Self::push_field_values(&self.game_object_fields, &mut values_stream);
        Self::push_field_values(&self.dynamic_object_fields, &mut values_stream);
        Self::push_field_values(&self.corpse_fields, &mut values_stream);

        let values_limit = self.values_limit();

        (values_stream, values_limit)
    }

    fn field_offsets<F: FieldEnum>(
        &self,
        group: &str,
        fields: &BTreeMap<F, FieldValue>,
        ctx: &mut MetadataContext,
    ) {
        // Only set mask bits contribute a u32 to the wire stream. A Values
        // block can omit the object type and even one half of a GUID.
        for (field, value) in fields {
            let base = F::get_index(field);
            let limit = base + F::get_layout_slots(field);
            let first = self.raw_indices.partition_point(|&slot| slot < base);
            let end = self.raw_indices.partition_point(|&slot| slot < limit);
            if first == end {
                continue;
            }

            let key = format!("{}/{}/{}", ctx.current_key, group, field.get_field_name());
            let offset = ctx.offset + first * 4;
            ctx.metadata.insert(
                key.clone(),
                MetadataValue {
                    offset,
                    size: (end - first) * 4,
                },
            );
            if !value.is_array_like() {
                if matches!(value, FieldValue::TwoShorts(_)) {
                    Self::short_offsets(ctx, &key, offset);
                }
                continue;
            }

            let stride = match value {
                FieldValue::CustomArray(rows) => rows.first().map_or(1, |row| row.len().max(1)),
                _ => value.element_stride_slots(),
            };
            for (i, &slot) in self.raw_indices[first..end].iter().enumerate() {
                let relative = (slot - base) as usize;
                let index = relative / stride;
                let element = format!("{key}/{index}");
                let offset = offset + i * 4;
                ctx.metadata
                    .entry(element.clone())
                    .or_insert(MetadataValue { offset, size: 0 })
                    .size += 4;

                match value {
                    FieldValue::CustomArray(rows) => {
                        let column = relative % stride;
                        let part = format!("{element}/{column}");
                        ctx.metadata
                            .insert(part.clone(), MetadataValue { offset, size: 4 });
                        if let Some(Some(FieldValue::TwoShorts(_))) =
                            rows.get(index).and_then(|row| row.get(column))
                        {
                            Self::short_offsets(ctx, &part, offset);
                        }
                    }
                    FieldValue::TwoShortsArray(_) => Self::short_offsets(ctx, &element, offset),
                    _ => {}
                }
            }
        }
    }

    fn short_offsets(ctx: &mut MetadataContext, key: &str, offset: usize) {
        for index in 0..2 {
            ctx.metadata.insert(
                format!("{key}/{index}"),
                MetadataValue {
                    offset: offset + index * 2,
                    size: 2,
                },
            );
        }
    }
}

impl BinRead for UpdateData {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        _: Self::Args<'_>,
    ) -> BinResult<Self> {
        let blocks_amount = u8::read_options(reader, endian, ())?;

        let mut out = Self::default();
        if blocks_amount == 0 {
            return Ok(out);
        }

        let mut mask_bits = Vec::with_capacity(blocks_amount as usize * 32);
        for _ in 0..blocks_amount {
            let mut mask = u32::read_options(reader, endian, ())?;
            for _ in 0..32 {
                mask_bits.push((mask & 1) == 1);
                mask >>= 1;
            }
        }

        let indices: Vec<u32> = mask_bits
            .iter()
            .enumerate()
            .filter_map(|(i, &value)| if value { Some(i as u32) } else { None })
            .collect();

        out.blocks_amount = blocks_amount;
        out.raw_indices = indices.clone();

        let mut update_blocks: BTreeMap<u32, u32> = BTreeMap::new();
        for idx in indices {
            let v = u32::read_options(reader, endian, ())?;
            update_blocks.insert(idx, v);
        }

        out.object_fields = {
            let blocks = UpdateData::build_blocks(&update_blocks, 0, ObjectField::get_limit());
            ObjectField::read_from(blocks).unwrap_or_default()
        };

        let object_type_mask = out
            .object_fields
            .get(&ObjectField::Type)
            .and_then(|field| {
                if let FieldValue::Integer(mask) = field {
                    Some(ObjectTypeMask::from_bits_truncate(*mask))
                } else {
                    None
                }
            })
            .unwrap_or(ObjectTypeMask::NONE);

        out.object_type_mask = object_type_mask;

        if object_type_mask.contains(ObjectTypeMask::UNIT) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ObjectField::get_limit() + 1,
                UnitField::get_limit(),
            );
            out.unit_fields = UnitField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::PLAYER) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                UnitField::get_limit() + 1,
                PlayerField::get_limit(),
            );
            out.player_fields = PlayerField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::ITEM) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ObjectField::get_limit() + 1,
                ItemField::get_limit(),
            );
            out.item_fields = ItemField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::GAMEOBJECT) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ObjectField::get_limit() + 1,
                GameObjectField::get_limit(),
            );
            out.game_object_fields = GameObjectField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::DYNAMICOBJECT) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ObjectField::get_limit() + 1,
                DynamicObjectField::get_limit(),
            );
            out.dynamic_object_fields = DynamicObjectField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::CONTAINER) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ItemField::get_limit() + 1,
                ContainerField::get_limit(),
            );
            out.container_fields = ContainerField::read_from(blocks).unwrap_or_default();
        }

        if object_type_mask.contains(ObjectTypeMask::CORPSE) || object_type_mask.is_empty() {
            let blocks = UpdateData::build_blocks(
                &update_blocks,
                ObjectField::get_limit() + 1,
                CorpseField::get_limit(),
            );
            out.corpse_fields = CorpseField::read_from(blocks).unwrap_or_default();
        }

        Ok(out)
    }
}

impl BinWrite for UpdateData {
    type Args<'a> = ();

    fn write_options<W: Write + Seek>(
        &self,
        writer: &mut W,
        endian: Endian,
        _: Self::Args<'_>,
    ) -> BinResult<()> {
        let (update_fields, values_limit) = self.collect_update_fields();

        // blocks_amount
        let blocks_amount: u8 = values_limit.div_ceil(32) as u8;
        u8::write_options(&blocks_amount, writer, endian, ())?;

        // mask
        let mut mask_vec: Vec<u32> = vec![0; blocks_amount as usize];
        for index in update_fields.keys() {
            let bi = (index / 32) as usize;
            let bit = index % 32;
            mask_vec[bi] |= 1 << bit;
        }
        for m in &mask_vec {
            u32::write_options(m, writer, endian, ())?;
        }

        // values
        for v in update_fields.values() {
            u32::write_options(v, writer, endian, ())?;
        }

        Ok(())
    }
}

impl CalculateMetadata for UpdateData {
    fn calculate<'a>(&self, ctx: &'a mut MetadataContext) -> &'a mut MetadataContext {
        let start = ctx.offset;
        // The entire update includes the word count and mask. Individual
        // fields point only at their values, in ascending mask-bit order.
        ctx.offset += 1 + self.blocks_amount as usize * 4;
        self.field_offsets("object_fields", &self.object_fields, ctx);
        self.field_offsets("unit_fields", &self.unit_fields, ctx);
        self.field_offsets("player_fields", &self.player_fields, ctx);
        self.field_offsets("item_fields", &self.item_fields, ctx);
        self.field_offsets("container_fields", &self.container_fields, ctx);
        self.field_offsets("game_object_fields", &self.game_object_fields, ctx);
        self.field_offsets("dynamic_object_fields", &self.dynamic_object_fields, ctx);
        self.field_offsets("corpse_fields", &self.corpse_fields, ctx);
        ctx.offset += self.raw_indices.len() * 4;
        ctx.metadata.insert(
            ctx.current_key.clone(),
            MetadataValue {
                offset: start,
                size: ctx.offset - start,
            },
        );
        ctx
    }
}

bitflags! {
    #[derive(Default, Debug, Clone, Copy, PartialEq, Eq, BitflagExtras)]
    #[bitflags_repr(i32)]
    pub struct ObjectTypeMask: i32 {
        const NONE = 0x0000;
        const OBJECT = 0x0001;
        const ITEM = 0x0002;
        const CONTAINER = 0x0004;
        const UNIT = 0x0008;
        const PLAYER = 0x0010;
        const GAMEOBJECT = 0x0020;
        const DYNAMICOBJECT = 0x0040;
        const CORPSE = 0x0080;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn sparse_values_use_physical_offsets_even_without_the_object_type() {
        // QuestLog[1] contains just a TwoShorts column. InvSlot[1] has
        // only its high word, InvSlot[3] has both. The last slot is unknown.
        let mut bytes = vec![42];
        bytes.resize(1 + 42 * 4, 0);
        for index in [165, 327, 330, 331, 1330] {
            bytes[1 + index / 8] |= 1 << (index % 8);
            bytes.extend((index as u32).to_le_bytes());
        }
        let data = UpdateData::read_le(&mut Cursor::new(&bytes)).unwrap();
        let mut ctx = MetadataContext {
            current_key: "update".to_string(),
            offset: 8,
            ..Default::default()
        };
        data.calculate(&mut ctx);
        let base = 8 + 1 + 42 * 4;
        assert_eq!(ctx.offset, 8 + bytes.len());
        assert_eq!(ctx.metadata["update"].size, bytes.len());
        for (path, offset, size) in [
            ("QuestLog/1", 0, 4),
            ("QuestLog/1/2", 0, 4),
            ("QuestLog/1/2/1", 2, 2),
            ("InvSlot", 4, 12),
            ("InvSlot/1", 4, 4),
            ("InvSlot/3", 8, 8),
        ] {
            let span = &ctx.metadata[&format!("update/player_fields/{path}")];
            assert_eq!((span.offset, span.size), (base + offset, size), "{path}");
        }
        assert!(!ctx.metadata.contains_key("update/player_fields/InvSlot/2"));
    }
}
