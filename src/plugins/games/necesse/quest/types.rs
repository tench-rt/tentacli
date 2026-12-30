use super::super::{catalog, decode::Decoder, inventory, social};
use anyhow::Result;

pub(super) fn spawn(d: &mut Decoder<'_>, kind: u16) -> Result<()> {
    // KillMobsQuest writes its objective definitions before the common
    // quest UID, followed by one progress counter per objective.
    match kind {
        0 | 2 => {
            let n = d.u16("count")?;
            d.list("objectives", n.into(), |d, _| {
                let count = d.u16("mob_count")?;
                d.values("mob_ids", count.into(), |d, k| d.i32(k).map(|_| ()))?;
                d.u16("kills_required")?;
                Ok(())
            })?;
            d.i32("quest_uid")?;
            d.values("kills", n.into(), |d, k| d.u16(k).map(|_| ()))?;
            if kind == 0 {
                if d.flag("has_title")? {
                    d.content("title", social::types::message)?;
                }
                return Ok(());
            }
        }
        1 => {
            d.i32("quest_uid")?;
            let n = d.u16("count")?;
            d.list("deliveries", n.into(), |d, _| {
                d.registry("item", catalog::ITEM)?;
                d.i32("amount")?;
                Ok(())
            })?;
        }
        3 => {
            d.i32("quest_uid")?;
            d.i32("mob_id")?;
            d.u16("critters_required")?;
        }
        _ => anyhow::bail!("Unknown Necesse quest type {kind}"),
    }
    if d.flag("has_villager")? {
        d.group("villager", social::types::message)?;
    }
    let n = d.u16("reward_count")?;
    d.list("rewards", n.into(), |d, _| inventory::types::stack(d))
}

// StoryObjectiveManager.writeCharacterPacket walks the vanilla registry
// in order. Only changes carry IDs. Claim status follows completed goals.
const OBJECTIVES: &[&str] = &[
    "gettingstarted",
    "equippingtrinket",
    "craftpickaxe",
    "gomining",
    "startsettlement",
    "exploringnecesse",
    "recruitsettler",
    "defeatevilsprotector",
    "defeatqueenspider",
    "defeatvoidwizard",
    "defeatchieftain",
    "defeatswampguardian",
    "defeatancientvulture",
    "defeatpiratecaptain",
    "defeatreaper",
    "defeatcryoqueen",
    "defeatthecursedcrone",
    "defeatpestwarden",
    "defeatsageandgrit",
    "defeatfallenwizard",
    "completetieroneincursion",
    "completetierfiveincursion",
    "defeatascendedwizard",
];

pub(in super::super) fn story(d: &mut Decoder<'_>, delta: bool) -> Result<()> {
    let n = if delta {
        d.u16("objective_count")? as usize
    } else {
        d.flag("hide_objectives")?;
        OBJECTIVES.len()
    };
    d.list("objectives", n, |d, i| {
        let id = if delta {
            usize::from(d.u16("objective_id")?)
        } else {
            i
        };
        if let Some(name) = OBJECTIVES.get(id) {
            d.set("objective", *name);
        }
        if d.flag("completed")? {
            d.flag("claimed")?;
        }
        match id {
            0 => {
                d.flag("first_log")?;
            }
            1 => {
                d.flag("has_trinket")?;
                d.flag("equipped_trinket")?;
                d.f32("leather_dashers_buffer")?;
            }
            2 => {
                d.flag("obtained_18_logs")?;
                d.flag("used_workstation")?;
            }
            3 => {
                d.flag("visited_cave")?;
                d.flag("obtained_ore")?;
                d.flag("obtained_stone")?;
                d.flag("opened_forge")?;
            }
            5 => {
                d.flag("opened_journal")?;
            }
            6 => {
                d.flag("recruited_settler")?;
                d.flag("assigned_bed")?;
                d.flag("added_storage")?;
            }
            _ => {}
        }
        Ok(())
    })
}
