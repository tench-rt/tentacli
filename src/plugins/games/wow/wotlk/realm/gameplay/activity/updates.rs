use super::{Activity, Opcode, Value, event, label, named, spell_label};
use crate::plugins::games::wow::wotlk::realm::object::PowerType;

pub(super) fn auras(op: u16, row: &Value, events: &mut Vec<Activity>) -> Option<()> {
    if op == Opcode::SMSG_AURA_UPDATE {
        let target = row["guid"].as_u64()?;
        events.push(aura(row, target, row, None)?);
    } else {
        let target = row["target_guid"].as_u64()?;
        for (i, info) in row["aura_info"].as_array()?.iter().enumerate() {
            events.push(aura(row, target, info, Some(i))?);
        }
    }
    Some(())
}

fn aura(row: &Value, target: u64, info: &Value, index: Option<usize>) -> Option<Activity> {
    let owner = label(row, target);
    let slot = info["aura_slot"].as_u64()?;
    let caster = info["caster_guid"].as_u64().unwrap_or_default();
    let (kind, path, text) = if let Some(i) = index {
        // A visibility snapshot lists existing effects, not new applications.
        let spell = named(info, "aura_id", "aura_name")?;
        (
            "AURA_STATE",
            format!("aura_info/{i}/aura_id"),
            format!("{spell} · {owner}"),
        )
    } else if info["spell_id"] == 0 {
        (
            "AURA_REMOVED",
            "aura_slot".into(),
            format!("Slot {slot} · {owner}"),
        )
    } else {
        let spell = spell_label(info)?;
        (
            "AURA_UPDATE",
            "spell_id".into(),
            format!("{spell} · {owner}"),
        )
    };
    let mut entry = event(kind, &path, text, &[target, caster]);
    entry.group_by("AURA_UPDATE", target, owner, None);
    entry.details = &[
        ("Target", "/target_guid"),
        ("Target", "/guid"),
        ("Name", "spell_name"),
        ("Name", "aura_name"),
        ("Spell", "spell_id"),
        ("Spell", "aura_id"),
        ("Slot", "aura_slot"),
        ("Caster", "caster_guid"),
        ("Flags", "aura_flags"),
        ("Level", "aura_level"),
        ("Stacks/charges", "stacks_or_charges"),
        ("Remaining (ms)", "aura_duration"),
        ("Maximum (ms)", "aura_max_duration"),
    ];
    Some(entry)
}

pub(super) fn power_name(row: &Value) -> Option<String> {
    let id = row["power_type"].as_u64()?;
    Some(
        match u8::try_from(id)
            .ok()
            .and_then(|id| PowerType::try_from(id).ok())
        {
            Some(PowerType::RunicPower) => "Runic power".into(),
            Some(power) => format!("{power:?}"),
            None => format!("Power #{id}"),
        },
    )
}

pub(super) fn power(op: u16, row: &Value) -> Option<Activity> {
    let amount = row["amount"].as_u64()?;
    let unit = power_name(row)?;
    let (mut entry, target) = if op == Opcode::SMSG_POWER_UPDATE {
        let id = row["guid"].as_u64()?;
        let text = format!("{} · {amount} {unit}", label(row, id));
        (event("POWER_UPDATE", "amount", text, &[id]), id)
    } else {
        let caster = row["caster_guid"].as_u64()?;
        let target = row["target_guid"].as_u64()?;
        let text = format!(
            "+{amount} {unit} · {} · {} → {}",
            spell_label(row)?,
            label(row, caster),
            label(row, target)
        );
        (event("ENERGIZE", "amount", text, &[caster, target]), target)
    };
    entry.group_by("POWER_UPDATE", target, label(row, target), None);
    Some(entry)
}
