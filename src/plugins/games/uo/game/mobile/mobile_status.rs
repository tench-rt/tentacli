use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::fields::FixedString;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // Serial of the affected mobile, a player or creature. Its body ID may change while this
    // serial stays the same.
    serial: u32,
    // Fixed 30-byte character name. Padding is part of the header even for a short name.
    name: FixedString<30>,
    // Health in the scale exposed to this viewer. Other mobiles may advertise a normalized
    // pair instead of their exact hit points.
    hits: u16,
    max_hits: u16,
    // Whether the receiver may edit this name, for example on a pet.
    can_rename: u8,
    // ServUO MobileStatus format selector. Zero ends the compact form here. Higher values
    // gate groups of fields at different offsets below.
    status_type: u8,
    // Base attributes and resource pools for a detailed status record.
    #[br(if(status_type > 0))]
    stats: Option<Stats>,
    // Carrying capacity in the same weight units as Stats.weight.
    #[br(if(status_type >= 5))]
    max_weight: Option<u16>,
    // Race ID sent separately from gender in the extended status layout.
    #[br(if(status_type >= 5))]
    race: Option<u8>,
    // Limit on the combined strength, dexterity and intelligence of this character.
    #[br(if(status_type >= 3))]
    stat_cap: Option<u16>,
    // Control slots in use and their limit. A single pet can occupy multiple slots.
    #[br(if(status_type >= 3))]
    followers: Option<u8>,
    #[br(if(status_type >= 3))]
    max_followers: Option<u8>,
    // Elemental resistances and weapon damage range from format 4 onward.
    #[br(if(status_type >= 4))]
    combat: Option<CombatStats>,
    // Format 6 can extend the status with the AOS bonus list in protocol order.
    #[br(if(status_type >= 6), try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    modifiers: Option<Modifiers>,
    // Shards may append their own words or send a partial status block.
    #[br(parse_with = binrw::helpers::until_eof)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extra_modifiers: Vec<i16>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Stats {
    // Sex flag for this mobile. Race is a separate field in newer forms.
    female: u8,
    // Primary attributes in wire order, followed by stamina and mana as current/maximum
    // pairs.
    strength: u16,
    dexterity: u16,
    intelligence: u16,
    stamina: u16,
    max_stamina: u16,
    mana: u16,
    max_mana: u16,
    // Balance reported by the shard for the status display.
    gold: u32,
    // Armor rating on classic shards or physical resistance with Age of Shadows rules.
    armor: i16,
    // Current carried weight, excluding the capacity supplied later in format 5 and up.
    weight: u16,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct CombatStats {
    // Effective resistances for the four nonphysical damage types. Signed values allow
    // vulnerabilities.
    fire_resistance: i16,
    cold_resistance: i16,
    poison_resistance: i16,
    energy_resistance: i16,
    // Equipment and character luck used for loot rolls.
    luck: i16,
    // Displayed lower and upper bounds of weapon damage per hit.
    min_damage: u16,
    max_damage: u16,
    // Chivalry points available for abilities that consume tithes.
    tithing_points: u32,
}

// ServUO MobileStatus writes AOS.GetStatus indices 0..=14 for Classic
// clients, followed by 15..=28 for Enhanced clients.
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Modifiers {
    // Caps for physical, fire, cold, poison and energy resistance in that order. Current
    // ratings are in Stats and CombatStats.
    max_physical_resistance: i16,
    max_fire_resistance: i16,
    max_cold_resistance: i16,
    max_poison_resistance: i16,
    max_energy_resistance: i16,
    // Defense bonus followed by its cap. The next fields affect hit chance, swing speed and
    // damage separately.
    defense_chance_increase: i16,
    max_defense_chance_increase: i16,
    hit_chance_increase: i16,
    swing_speed_increase: i16,
    damage_increase: i16,
    // Reagent-use reduction, separate from the mana cost reduction below.
    lower_reagent_cost: i16,
    spell_damage_increase: i16,
    // Shortens the delay before casting again. The next word modifies casting speed itself.
    faster_cast_recovery: i16,
    faster_casting: i16,
    lower_mana_cost: i16,
    // Enhanced-client suffix. A complete Classic modifier block can end before this field.
    #[br(try)]
    #[serde(skip_serializing_if = "Option::is_none")]
    enhanced: Option<EnhancedModifiers>,
}

#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct EnhancedModifiers {
    // Regeneration modifiers for health, stamina and mana in wire order.
    hits_regen: i16,
    stamina_regen: i16,
    mana_regen: i16,
    // Physical damage reflection bonus.
    reflect_physical_damage: i16,
    // Bonus to the strength of potion effects.
    enhance_potions: i16,
    // Bonuses to the three primary attributes in STR, DEX, INT order.
    bonus_strength: i16,
    bonus_dexterity: i16,
    bonus_intelligence: i16,
    // Separate resource deductions in HP, stamina, mana order.
    hits_penalty: i16,
    stamina_penalty: i16,
    mana_penalty: i16,
    // Resource bonuses in the same order. Keep distinct from the penalties above.
    bonus_hits: i16,
    bonus_stamina: i16,
    bonus_mana: i16,
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        Incoming::unpack(packet).map(drop)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
