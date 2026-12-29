//! ClassicUO book IDs are one-based on the wire. ServUO subtracts one
//! before dispatching a request. Gaps between schools are not spell IDs.
//! See ClassicUO Game/Data/SpellDefinition.cs and the Spells* books.

pub fn name(id: u16) -> Option<&'static str> {
    let index = SPELLS.binary_search_by_key(&id, |spell| spell.0).ok()?;
    Some(SPELLS[index].1)
}

// Restrict this to speech explicitly tagged as Spell. A shared incantation
// on a custom shard cannot prove a particular spell succeeded.
pub fn incantation(text: &str) -> Option<(u16, &'static str)> {
    let words = text.trim();
    if words.is_empty() {
        return None;
    }
    let mut matched = SPELLS
        .iter()
        .filter(|spell| spell.2.eq_ignore_ascii_case(words));
    let &(id, name, _) = matched.next()?;
    matched.next().is_none().then_some((id, name))
}

const SPELLS: &[(u16, &str, &str)] = &[
    // Magery
    (1, "Clumsy", "Uus Jux"),
    (2, "Create Food", "In Mani Ylem"),
    (3, "Feeblemind", "Rel Wis"),
    (4, "Heal", "In Mani"),
    (5, "Magic Arrow", "In Por Ylem"),
    (6, "Night Sight", "In Lor"),
    (7, "Reactive Armor", "Flam Sanct"),
    (8, "Weaken", "Des Mani"),
    (9, "Agility", "Ex Uus"),
    (10, "Cunning", "Uus Wis"),
    (11, "Cure", "An Nox"),
    (12, "Harm", "An Mani"),
    (13, "Magic Trap", "In Jux"),
    (14, "Magic Untrap", "An Jux"),
    (15, "Protection", "Uus Sanct"),
    (16, "Strength", "Uus Mani"),
    (17, "Bless", "Rel Sanct"),
    (18, "Fireball", "Vas Flam"),
    (19, "Magic Lock", "An Por"),
    (20, "Poison", "In Nox"),
    (21, "Telekinesis", "Ort Por Ylem"),
    (22, "Teleport", "Rel Por"),
    (23, "Unlock", "Ex Por"),
    (24, "Wall of Stone", "In Sanct Ylem"),
    (25, "Arch Cure", "Vas An Nox"),
    (26, "Arch Protection", "Vas Uus Sanct"),
    (27, "Curse", "Des Sanct"),
    (28, "Fire Field", "In Flam Grav"),
    (29, "Greater Heal", "In Vas Mani"),
    (30, "Lightning", "Por Ort Grav"),
    (31, "Mana Drain", "Ort Rel"),
    (32, "Recall", "Kal Ort Por"),
    (33, "Blade Spirits", "In Jux Hur Ylem"),
    (34, "Dispel Field", "An Grav"),
    (35, "Incognito", "Kal In Ex"),
    (36, "Magic Reflection", "In Jux Sanct"),
    (37, "Mind Blast", "Por Corp Wis"),
    (38, "Paralyze", "An Ex Por"),
    (39, "Poison Field", "In Nox Grav"),
    (40, "Summon Creature", "Kal Xen"),
    (41, "Dispel", "An Ort"),
    (42, "Energy Bolt", "Corp Por"),
    (43, "Explosion", "Vas Ort Flam"),
    (44, "Invisibility", "An Lor Xen"),
    (45, "Mark", "Kal Por Ylem"),
    (46, "Mass Curse", "Vas Des Sanct"),
    (47, "Paralyze Field", "In Ex Grav"),
    (48, "Reveal", "Wis Quas"),
    (49, "Chain Lightning", "Vas Ort Grav"),
    (50, "Energy Field", "In Sanct Grav"),
    (51, "Flamestrike", "Kal Vas Flam"),
    (52, "Gate Travel", "Vas Rel Por"),
    (53, "Mana Vampire", "Ort Sanct"),
    (54, "Mass Dispel", "Vas An Ort"),
    (55, "Meteor Swarm", "Flam Kal Des Ylem"),
    (56, "Polymorph", "Vas Ylem Rel"),
    (57, "Earthquake", "In Vas Por"),
    (58, "Energy Vortex", "Vas Corp Por"),
    (59, "Resurrection", "An Corp"),
    (60, "Air Elemental", "Kal Vas Xen Hur"),
    (61, "Summon Daemon", "Kal Vas Xen Corp"),
    (62, "Earth Elemental", "Kal Vas Xen Ylem"),
    (63, "Fire Elemental", "Kal Vas Xen Flam"),
    (64, "Water Elemental", "Kal Vas Xen An Flam"),
    // Necromancy
    (101, "Animate Dead", "Uus Corp"),
    (102, "Blood Oath", "In Jux Mani Xen"),
    (103, "Corpse Skin", "In Agle Corp Ylem"),
    (104, "Curse Weapon", "An Sanct Gra Char"),
    (105, "Evil Omen", "Pas Tym An Sanct"),
    (106, "Horrific Beast", "Rel Xen Vas Bal"),
    (107, "Lich Form", "Rel Xen Corp Ort"),
    (108, "Mind Rot", "Wis An Ben"),
    (109, "Pain Spike", "In Sar"),
    (110, "Poison Strike", "In Vas Nox"),
    (111, "Strangle", "In Bal Nox"),
    (112, "Summon Familiar", "Kal Xen Bal"),
    (113, "Vampiric Embrace", "Rel Xen An Sanct"),
    (114, "Vengeful Spirit", "Kal Xen Bal Beh"),
    (115, "Wither", "Kal Vas An Flam"),
    (116, "Wraith Form", "Rel Xen Um"),
    (117, "Exorcism", "Ort Corp Grav"),
    // Chivalry
    (201, "Cleanse by Fire", "Expor Flamus"),
    (202, "Close Wounds", "Obsu Vulni"),
    (203, "Consecrate Weapon", "Consecrus Arma"),
    (204, "Dispel Evil", "Dispiro Malas"),
    (205, "Divine Fury", "Divinum Furis"),
    (206, "Enemy of One", "Forul Solum"),
    (207, "Holy Light", "Augus Luminos"),
    (208, "Noble Sacrifice", "Dium Prostra"),
    (209, "Remove Curse", "Extermo Vomica"),
    (210, "Sacred Journey", "Sanctum Viatas"),
    // Bushido
    (401, "Honorable Execution", ""),
    (402, "Confidence", ""),
    (403, "Evasion", ""),
    (404, "Counter Attack", ""),
    (405, "Lightning Strike", ""),
    (406, "Momentum Strike", ""),
    // Ninjitsu
    (501, "Focus Attack", ""),
    (502, "Death Strike", ""),
    (503, "Animal Form", ""),
    (504, "Ki Attack", ""),
    (505, "Surprise Attack", ""),
    (506, "Backstab", ""),
    (507, "Shadowjump", ""),
    (508, "Mirror Image", ""),
    // Spellweaving
    (601, "Arcane Circle", "Myrshalee"),
    (602, "Gift of Renewal", "Olorisstra"),
    (603, "Immolating Weapon", "Thalshara"),
    (604, "Attunement", "Haeldril"),
    (605, "Thunderstorm", "Erelonia"),
    (606, "Nature's Fury", "Rauvvrae"),
    (607, "Summon Fey", "Alalithra"),
    (608, "Summon Fiend", "Nylisstra"),
    (609, "Reaper Form", "Tarisstree"),
    (610, "Wildfire", "Haelyn"),
    (611, "Essence of Wind", "Anathrae"),
    (612, "Dryad Allure", "Rathril"),
    (613, "Ethereal Voyage", "Orlavdra"),
    (614, "Word of Death", "Nyraxle"),
    (615, "Gift of Life", "Illorae"),
    (616, "Arcane Empowerment", "Aslavdra"),
    // Mysticism
    (678, "Nether Bolt", "In Corp Ylem"),
    (679, "Healing Stone", "Kal In Mani"),
    (680, "Purge Magic", "An Ort Sanct"),
    (681, "Enchant", "In Ort Ylem"),
    (682, "Sleep", "In Zu"),
    (683, "Eagle Strike", "Kal Por Xen"),
    (684, "Animated Weapon", "In Jux Por Ylem"),
    (685, "Stone Form", "In Rel Ylem"),
    (686, "Spell Trigger", "In Vas Ort Ex"),
    (687, "Mass Sleep", "Vas Zu"),
    (688, "Cleansing Winds", "In Vas Mani Hur"),
    (689, "Bombard", "Corp Por Ylem"),
    (690, "Spell Plague", "Vas Rel Jux Ort"),
    (691, "Hail Storm", "Kal Des Ylem"),
    (692, "Nether Cyclone", "Grav Hur"),
    (693, "Rising Colossus", "Kal Vas Xen Corp Ylem"),
    // Mastery
    (701, "Inspire", "Uus Por"),
    (702, "Invigorate", "An Zu"),
    (703, "Resilience", "Kal Mani Tym"),
    (704, "Perseverance", "Uus Jux Sanct"),
    (705, "Tribulation", "In Jux Hur Rel"),
    (706, "Despair", "Kal Des Mani Tym"),
    (707, "Death Ray", "In Grav Corp"),
    (708, "Ethereal Burst", "Uus Ort Grav"),
    (709, "Nether Blast", "In Vas Xen Por"),
    (710, "Mystic Weapon", "Vas Ylem Wis"),
    (711, "Command Undead", "In Corp Xen Por"),
    (712, "Conduit", "Uus Corp Grav"),
    (713, "Mana Shield", "Faerkulggen"),
    (714, "Summon Reaper", "Lartarisstree"),
    (715, "Enchanted Summoning", ""),
    (716, "Anticipate Hit", ""),
    (717, "Warcry", ""),
    (718, "Intuition", ""),
    (719, "Rejuvenate", ""),
    (720, "Holy Fist", ""),
    (721, "Shadow", ""),
    (722, "White Tiger Form", ""),
    (723, "Flaming Shot", ""),
    (724, "Playing The Odds", ""),
    (725, "Thrust", ""),
    (726, "Pierce", ""),
    (727, "Stagger", ""),
    (728, "Toughness", ""),
    (729, "Onslaught", ""),
    (730, "Focused Eye", ""),
    (731, "Elemental Fury", ""),
    (732, "Called Shot", ""),
    (733, "Warrior's Gifts", ""),
    (734, "Shield Bash", ""),
    (735, "Bodyguard", ""),
    (736, "Heighten Senses", ""),
    (737, "Tolerance", ""),
    (738, "Injected Strike", ""),
    (739, "Potency", ""),
    (740, "Rampage", ""),
    (741, "Fists of Fury", ""),
    (742, "Knockout", ""),
    (743, "Whispering", ""),
    (744, "Combat Training", ""),
    (745, "Boarding", ""),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_spell_books_have_distinct_ids_and_unambiguous_words() {
        assert!(SPELLS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for &(id, expected, words) in SPELLS {
            assert_eq!(name(id), Some(expected));
            if !words.is_empty() {
                assert_eq!(incantation(words), Some((id, expected)));
            }
        }
        for id in [0, 65, 100, 301, 677, 694, 746, u16::MAX] {
            assert_eq!(name(id), None);
        }
        assert_eq!(incantation(""), None);
        assert_eq!(incantation("In Mani!"), None);
    }
}
