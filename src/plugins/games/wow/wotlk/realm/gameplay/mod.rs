//! Gameplay messages are observations. Only object updates change ObjectMap.
mod activity;
mod catalog;
mod combat;
mod interactions;
mod items;
mod requests;

use async_trait::async_trait;
use serde_json::{Map, Value};
use std::sync::Arc;
use tokio::sync::RwLock;

use super::{object, spell};
use crate::client::prelude::*;
use crate::plugins::games::wow::wotlk::opcodes::Opcode;

pub(super) use activity::collect;

pub(super) struct GameplayProcessor;
struct Decode(fn(&mut Packet) -> anyhow::Result<()>);

impl Processor for GameplayProcessor {
    fn init(&mut self, _: &mut CtxMap) -> anyhow::Result<()> {
        catalog::preload();
        Ok(())
    }

    fn inspect_outgoing(&self, packet: &mut Packet, ctx: &CtxMap) -> anyhow::Result<()> {
        let PacketOpcode::U32(opcode) = packet.metadata.opcode else {
            return Ok(());
        };
        let Some(Decode(decode)) = requests::decoder(opcode) else {
            return Ok(());
        };
        if packet.metadata.offsets_info.is_empty() || packet.content.json.is_empty() {
            decode(packet)?;
        }
        describe(packet, ctx)
    }

    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        let decode = Decode(match u16::try_from(opcode)? {
            // Earlier processors have already decoded these.
            // Capture cached names at the same point in the packet stream.
            Opcode::SMSG_MONSTER_MOVE
            | Opcode::SMSG_MONSTER_MOVE_TRANSPORT
            | Opcode::SMSG_DESTROY_OBJECT
            | Opcode::SMSG_LEARNED_SPELL
            | Opcode::SMSG_AURA_UPDATE
            | Opcode::SMSG_AURA_UPDATE_ALL
            | Opcode::SMSG_MESSAGECHAT
            | Opcode::SMSG_EMOTE
            | Opcode::SMSG_TEXT_EMOTE => |_| Ok(()),
            op if activity::player_action(op).is_some() => |_| Ok(()),
            Opcode::SMSG_NEW_WORLD => |p| interactions::NewWorld::unpack(p).map(drop),
            Opcode::SMSG_SUMMON_REQUEST => |p| interactions::SummonRequest::unpack(p).map(drop),
            Opcode::MSG_CHANNEL_START => |p| interactions::ChannelStart::unpack(p).map(drop),
            Opcode::SMSG_ZONE_UNDER_ATTACK => {
                |p| interactions::ZoneUnderAttack::unpack(p).map(drop)
            }
            Opcode::SMSG_ITEM_PUSH_RESULT => |p| items::ItemPush::unpack(p).map(drop),
            Opcode::SMSG_ENCHANTMENTLOG => |p| items::Enchantment::unpack(p).map(drop),
            Opcode::SMSG_SPELLLOGEXECUTE => |p| items::Execute::unpack(p).map(drop),
            Opcode::SMSG_ACHIEVEMENT_EARNED => |p| interactions::Achievement::unpack(p).map(drop),
            Opcode::SMSG_ATTACKSTART => |p| combat::AttackStart::unpack(p).map(drop),
            Opcode::SMSG_ATTACKSTOP => |p| combat::AttackStop::unpack(p).map(drop),
            Opcode::SMSG_ATTACKERSTATEUPDATE => |p| combat::Swing::unpack(p).map(drop),
            Opcode::SMSG_SPELL_START => |p| spell::SpellStart::unpack(p).map(drop),
            Opcode::SMSG_SPELL_GO => |p| spell::SpellGo::unpack(p).map(drop),
            Opcode::SMSG_SPELLHEALLOG => |p| spell::HealLog::unpack(p).map(drop),
            Opcode::SMSG_PERIODICAURALOG => |p| combat::Periodic::unpack(p).map(drop),
            Opcode::SMSG_POWER_UPDATE => |p| combat::PowerUpdate::unpack(p).map(drop),
            Opcode::SMSG_SPELLENERGIZELOG => |p| combat::Energize::unpack(p).map(drop),
            Opcode::SMSG_SPELLLOGMISS => |p| combat::SpellMiss::unpack(p).map(drop),
            Opcode::SMSG_SPELLNONMELEEDAMAGELOG => |p| combat::SpellDamage::unpack(p).map(drop),
            Opcode::SMSG_SPELL_FAILURE => |p| combat::SpellFailure::unpack(p).map(drop),
            Opcode::SMSG_CAST_RESULT => |p| combat::CastResult::unpack(p).map(drop),
            Opcode::SMSG_GOSSIP_MESSAGE => |p| interactions::Gossip::unpack(p).map(drop),
            Opcode::SMSG_QUESTGIVER_QUEST_LIST => |p| interactions::QuestList::unpack(p).map(drop),
            Opcode::SMSG_LIST_INVENTORY => |p| interactions::Inventory::unpack(p).map(drop),
            _ => return Ok(vec![]),
        });
        Ok(vec![Box::new(decode)])
    }
}

#[async_trait]
impl PacketHandler for Decode {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        ctx: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        (self.0)(packet)?;
        describe(packet, &*ctx.read().await)?;
        Ok(vec![])
    }
}

// Resolve names once. The live ObjectMap may be different when a history page
// is restored. A cached name has no corresponding bytes in this packet.
fn describe(packet: &mut Packet, ctx: &CtxMap) -> anyhow::Result<()> {
    if packet.content.json.is_empty() {
        return Ok(());
    }
    let mut row: Value = serde_json::from_str(&packet.content.json)?;
    let names = object::object_names(ctx);
    let mut changed = describe_entries(&mut row, names);
    if let Some(names) = names
        && row.get("object_names").is_none()
    {
        let objects = object::objects(ctx);
        let mut labels = Map::new();
        for id in object::source().references(&row) {
            let guid = object::PackedGuid(id);
            let name = objects
                .and_then(|map| map.get(&guid))
                .and_then(|object| names.name_for(object))
                .or_else(|| names.player(guid).map(|p| p.name()))
                .or_else(|| template_name(names, id));
            if let Some(name) = name.filter(|s| !s.is_empty()) {
                labels.insert(id.to_string(), Value::from(name));
            }
        }
        if !labels.is_empty() {
            row["object_names"] = Value::Object(labels);
            changed = true;
        }
    }
    if changed {
        packet.set_json(serde_json::to_string(&row)?);
    }
    Ok(())
}

fn template_name(names: &object::ObjectNameRegistry, id: u64) -> Option<&str> {
    // Bits 24..47 hold the template entry for WotLK creatures, vehicles
    // and game objects. Item GUIDs and pet numbers do not encode an entry.
    let entry = ((id >> 24) & 0xFF_FFFF) as u32;
    match id >> 52 {
        0xF13 | 0xF15 | 0xF53 | 0xF55 => names.creature(entry).map(|c| c.name()),
        0xF11 | 0xF51 => names.game_object(entry).map(|g| g.name()),
        _ => None,
    }
}

fn describe_entries(row: &mut Value, names: Option<&object::ObjectNameRegistry>) -> bool {
    use catalog::CATALOG;
    let mut changed = false;
    if let Some(id) = row["language"].as_u64()
        && let Some(language) = chat_language(id)
    {
        row["language_name"] = language.into();
        changed = true;
    }
    for (field, label) in [
        ("spell_id", "spell_name"),
        ("aura_id", "aura_name"),
        ("interrupted_spell_id", "interrupted_spell_name"),
        ("achievement_id", "achievement_name"),
        ("map_id", "map_name"),
        ("zone_id", "zone_name"),
        ("enchantment_id", "enchantment_name"),
        ("item_entry", "item_name"),
    ] {
        let Some(id) = row[field].as_u64().and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        // Map zero is the Eastern Kingdoms, not an absent ID.
        if (id == 0 && field != "map_id") || row.get(label).is_some() {
            continue;
        }
        let name = match field {
            "item_entry" => names.and_then(|n| n.item(id)).map(|item| item.name()),
            "achievement_id" => CATALOG.achievements.get(&id).map(AsRef::as_ref),
            "map_id" => CATALOG.maps.get(&id).map(AsRef::as_ref),
            "zone_id" => CATALOG.zones.get(&id).map(AsRef::as_ref),
            "enchantment_id" => CATALOG.enchantments.get(&id).map(AsRef::as_ref),
            _ => CATALOG.spells.get(&id).map(AsRef::as_ref),
        };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            row[label] = name.into();
            changed = true;
        }
    }
    // A multi-effect packet can reference a different item or interrupted
    // spell per target. Keep the resolved name beside that exact ID.
    for key in ["effects", "targets", "aura_info"] {
        if let Some(rows) = row.get_mut(key).and_then(Value::as_array_mut) {
            for entry in rows {
                changed |= describe_entries(entry, names);
            }
        }
    }
    changed
}

// WotLK build 12340 uses the same language IDs in both chat directions.
// Zero is Universal. Custom languages retain the numeric field on its own.
fn chat_language(id: u64) -> Option<&'static str> {
    Some(match id {
        0 => "Universal",
        1 => "Orcish",
        2 => "Darnassian",
        3 => "Taurahe",
        6 => "Dwarvish",
        7 => "Common",
        8 => "Demonic",
        9 => "Titan",
        10 => "Thalassian",
        11 => "Draconic",
        12 => "Kalimag",
        13 => "Gnomish",
        14 => "Troll",
        33 => "Gutterspeak",
        35 => "Draenei",
        36 => "Zombie",
        37 => "Gnomish Binary",
        38 => "Goblin Binary",
        0xffff_ffff => "Addon",
        _ => return None,
    })
}
