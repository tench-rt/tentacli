use super::super::decode::{Decoder, handler};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

handler!(|d| {
    // BaseWorldstate::RECORD_TYPE is a u16. Each packet has just one
    // kind, without per-record lengths. The next record can start mid-byte.
    let kind = d.u16("record_type")?;
    let count = d.count()?;
    ensure!(count <= 3000, "TES3MP dynamic batch exceeds maxRecords");
    let Some(layout) = layout(kind) else {
        // Preserve the unknown body as trailing bits in the packet inspector.
        return Ok(json!({"record_type": kind, "count": count}));
    };
    let records = d.array("records", count, |d, _| layout.read(d))?;
    Ok(json!({
        "record_type": kind,
        "record_kind": layout.name,
        "count": count,
        "records": records
    }))
});

struct Layout {
    name: &'static str,
    fields: &'static [(&'static str, Field)],
    overrides: &'static [&'static str],
}

impl Layout {
    fn read(&self, d: &mut Decoder<'_>) -> Result<Value> {
        let mut v = json!({});
        for (key, field) in self.fields {
            v[*key] = field.read(d, key)?;
        }
        // The base record is optional. Only derived records carry the
        // per-property override bits, even when the new value is empty.
        if v["base_id"] != "" && !self.overrides.is_empty() {
            v["overrides"] = d.field("overrides", |d| {
                let mut flags = json!({});
                for key in self.overrides {
                    flags[*key] = d.flag(key)?.into();
                }
                Ok(flags)
            })?;
        }
        Ok(v)
    }
}

enum Field {
    Text,
    U8,
    I16,
    U16,
    I32,
    U32,
    Float,
    PackedI32,
    PackedU32,
    Normalized,
    FourI32,
    Setting,
    Effects,
    Parts,
    Inventory,
}

impl Field {
    fn read(&self, d: &mut Decoder<'_>, key: &str) -> Result<Value> {
        Ok(match self {
            Self::Text => d.string(key)?.into(),
            Self::U8 => d.u8(key)?.into(),
            Self::I16 => (d.u16(key)? as i16).into(),
            Self::U16 => d.u16(key)?.into(),
            Self::I32 => d.i32(key)?.into(),
            Self::U32 => d.u32(key)?.into(),
            Self::Float => d.float(key)?.into(),
            Self::PackedI32 => i32::from_be_bytes(d.compressed(key)?).into(),
            Self::PackedU32 => u32::from_be_bytes(d.compressed(key)?).into(),
            // BitStream::WriteCompressed(float) clamps to [-1, 1].
            Self::Normalized => (f32::from(d.u16(key)?) / 32767.5 - 1.0).into(),
            Self::FourI32 => json!(d.record::<[i32; 4], 16>(key, false)?),
            Self::Setting => d.field(key, |d| {
                let ty = d.compressed::<1>("variable_type")?[0];
                let value = match ty {
                    2 => json!(d.float("value")?),
                    3 => json!(d.i32("value")?),
                    4 => json!(d.string("value")?),
                    _ => anyhow::bail!("Unknown TES3MP game setting type {ty}"),
                };
                Ok(json!({"variable_type": ty, "value": value}))
            })?,
            Self::Effects | Self::Parts | Self::Inventory => d.field(key, |d| {
                let count = d.count()?;
                // PacketRecordDynamic.hpp defines three distinct limits.
                let limit = match self {
                    Self::Effects => 100,
                    Self::Parts => 7,
                    _ => 1000,
                };
                ensure!(count <= limit, "Invalid TES3MP {key} count {count}");
                let items = d.array("entries", count, |d, _| {
                    Ok(match self {
                        // ESM::ENAMstruct. Attribute and skill -1 mean not
                        // applicable. Range is self (0), touch (1) or target (2).
                        Self::Effects => json!({
                            "effect_id": d.u16("effect_id")? as i16,
                            "attribute": d.u8("attribute")? as i8,
                            "skill": d.u8("skill")? as i8,
                            "range": d.i32("range")?,
                            "area": d.i32("area")?,
                            "duration": d.i32("duration")?,
                            "max": d.i32("max")?,
                            "min": d.i32("min")?
                        }),
                        Self::Parts => json!({
                            "part": d.u8("part")?,
                            "male": d.string("male")?,
                            "female": d.string("female")?
                        }),
                        _ => json!({
                            "ref_id": d.string("ref_id")?,
                            "count": i32::from_be_bytes(d.compressed("count")?)
                        }),
                    })
                })?;
                Ok(json!({"count": count, "entries": items}))
            })?,
        })
    }
}

// PacketRecordDynamic.cpp reads these in wire order. Widths come from
// components/esm/load*.hpp. Properties after the separator are packed
// flags and do not necessarily correspond one-to-one with the fields.
fn layout(kind: u16) -> Option<Layout> {
    macro_rules! layout{
        ($label:literal, $($field:ident:$ty:ident),* ; $($flag:ident),*)=>{
            Layout{name:$label,fields:&[$((stringify!($field),Field::$ty)),*],overrides:&[$(stringify!($flag)),*]}
        }
    }
    Some(match kind {
        0 => layout!("Activator",
            base_id: Text, id: Text, name: Text, model: Text, script: Text;
            name, model, script
        ),
        1 => layout!("Apparatus",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, subtype: PackedI32,
            weight: Normalized, value: PackedI32, quality: Normalized, script: Text;
            name, model, icon, subtype, weight, value, quality, script
        ),
        2 => layout!("Armor",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, subtype: I32,
            weight: Float, value: I32, health: I32, armor: I32, enchantment_charge: I32,
            enchantment_id: Text, script: Text, body_parts: Parts;
            name, model, icon, subtype, weight, value, health, armor_rating,
            enchantment_charge, enchantment_id, script, body_parts
        ),
        3 => layout!("Body part",
            base_id: Text, id: Text, model: Text, race: Text, subtype: U8, part: U8,
            vampire: U8, flags: U8;
            model, race, subtype, body_part_type, vampire_state, flags
        ),
        4 => layout!("Book",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, text: Text,
            weight: Float, value: I32, is_scroll: I32, skill_id: I32, enchantment_charge: I32,
            enchantment_id: Text, script: Text;
            name, model, icon, text, weight, value, scroll_state, skill_id, enchantment_charge,
            enchantment_id, script
        ),
        5 => layout!("Cell",
            base_id: Text, name: Text;
        ),
        6 => layout!("Clothing",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, subtype: I32,
            weight: Float, value: U16, enchantment_charge: U16, enchantment_id: Text,
            script: Text, body_parts: Parts;
            name, model, icon, subtype, weight, value, enchantment_charge, enchantment_id,
            script, body_parts
        ),
        7 => layout!("Container",
            base_id: Text, id: Text, name: Text, model: Text, weight: Float, flags: I32,
            script: Text, inventory: Inventory;
            name, model, weight, flags, script, inventory
        ),
        8 => layout!("Creature",
            base_id: Text, inventory_base_id: Text, id: Text, name: Text, model: Text,
            scale: Float, blood_type: I32, subtype: I32, level: I32, health: I32, magicka: I32,
            fatigue: I32, soul: I32, attack_0: I32, attack_1: I32, attack_2: I32,
            attack_3: I32, attack_4: I32, attack_5: I32, fight: U8, flee: U8, alarm: U8,
            services: I32, flags: U8, script: Text, inventory: Inventory;
            name, model, scale, blood_type, subtype, level, health, magicka, fatigue,
            soul_value, damage_chop, damage_slash, damage_thrust, ai_fight, ai_flee, ai_alarm,
            ai_services, flags, script, inventory
        ),
        9 => layout!("Door",
            base_id: Text, id: Text, name: Text, model: Text, open_sound: Text,
            close_sound: Text, script: Text;
            name, model, open_sound, close_sound, script
        ),
        10 => layout!("Enchantment",
            base_id: Text, id: Text, subtype: I32, cost: I32, charge: I32, flags: I32,
            effects: Effects;
            subtype, cost, charge, flags, effects
        ),
        11 => layout!("Game setting",
            base_id: Text, id: Text, setting: Setting;
        ),
        12 => layout!("Ingredient",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, weight: Float,
            value: I32, effect_id: FourI32, attributes: FourI32, skills: FourI32, script: Text;
            name, model, icon, weight, value, effects, script
        ),
        13 => layout!("Light",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, sound: Text,
            weight: Normalized, value: PackedI32, time: PackedI32, radius: PackedI32,
            color: PackedU32, flags: PackedI32, script: Text;
            name, model, icon, sound, weight, value, time, radius, color, flags, script
        ),
        14 => layout!("Lockpick",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, weight: Normalized,
            value: PackedI32, quality: Normalized, uses: PackedI32, script: Text;
            name, model, icon, weight, value, quality, uses, script
        ),
        15 => layout!("Miscellaneous",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, weight: Float,
            value: I32, is_key: I32, script: Text;
            name, model, icon, weight, value, key_state, script
        ),
        16 => layout!("NPC",
            base_id: Text, inventory_base_id: Text, id: Text, name: Text, flags: U8,
            race: Text, model: Text, hair: Text, head: Text, class: Text, faction: Text,
            script: Text, level: I16, health: U16, magicka: U16, fatigue: U16, fight: U8,
            flee: U8, alarm: U8, services: I32, npdt_type: U8, inventory: Inventory;
            name, gender, flags, race, model, hair, head, faction, script, level, health,
            magicka, fatigue, ai_fight, ai_flee, ai_alarm, ai_services, auto_calc, inventory
        ),
        17 => layout!("Potion",
            quantity: U32, base_id: Text, id: Text, name: Text, model: Text, icon: Text,
            weight: Float, value: I32, auto_calc: I32, script: Text, effects: Effects;
            name, model, icon, weight, value, auto_calc, script, effects
        ),
        18 => layout!("Probe",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, weight: Normalized,
            value: PackedI32, quality: Normalized, uses: PackedI32, script: Text;
            name, model, icon, weight, value, quality, uses, script
        ),
        19 => layout!("Repair",
            base_id: Text, id: Text, name: Text, model: Text, icon: Text, weight: Normalized,
            value: PackedI32, quality: Normalized, uses: PackedI32, script: Text;
            name, model, icon, weight, value, quality, uses, script
        ),
        20 => layout!("Script",
            base_id: Text, id: Text, script_text: Text;
            script_text
        ),
        21 => layout!("Sound",
            base_id: Text, id: Text, sound: Text, volume: U8, min_range: U8, max_range: U8;
            sound, volume, min_range, max_range
        ),
        22 => layout!("Spell",
            base_id: Text, id: Text, name: Text, subtype: I32, cost: I32, flags: I32,
            effects: Effects;
            name, subtype, cost, flags, effects
        ),
        23 => layout!("Static",
            base_id: Text, id: Text, model: Text;
            model
        ),
        24 => layout!("Weapon",
            quantity: U32, base_id: Text, id: Text, name: Text, model: Text, icon: Text,
            subtype: I16, weight: Float, value: I32, health: U16, speed: Float, reach: Float,
            chop_0: U8, chop_1: U8, slash_0: U8, slash_1: U8, thrust_0: U8, thrust_1: U8,
            flags: I32, enchantment_charge: U16, enchantment_id: Text, script: Text;
            name, model, icon, subtype, weight, value, health, speed, reach, damage_chop,
            damage_slash, damage_thrust, flags, enchantment_charge, enchantment_id, script
        ),
        _ => return None,
    })
}
