//! Vanilla Necesse over direct-IP UDP. The observer uses its own player slot.
mod ability;
mod activity;
mod catalog;
mod combat;
pub mod config;
mod container;
mod decode;
mod effect;
mod events;
mod gnd;
mod inventory;
mod item;
mod level;
mod mob;
mod object;
pub mod opcodes;
mod party;
mod player;
mod projectile;
mod quest;
mod session;
mod settlement;
mod social;
mod stats;
mod transport;
mod world;

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;

use crate::client::prelude::*;
use std::sync::OnceLock;

pub const PLUGIN_LABEL: &str = "necesse";
const CONFIG: &str = "necesse/connection.toml";

#[derive(Default)]
pub struct NecessePlugin {
    config: OnceLock<config::Config>,
}

impl NecessePlugin {
    pub fn new(config: config::Config) -> Self {
        Self {
            config: OnceLock::from(config),
        }
    }

    fn connection(&self) -> anyhow::Result<&config::Connection> {
        if let Some(cfg) = self.config.get() {
            return Ok(&cfg.connection);
        }
        let cfg = ConfigParser::parse_from_file(CONFIG)?;
        Ok(&self.config.get_or_init(|| cfg).connection)
    }
}

#[derive(Default)]
pub struct Processors;

impl ProcessorPlugin for Processors {
    fn label(&self) -> ServerLabel {
        PLUGIN_LABEL
    }

    fn object_source(&self) -> Option<ObjectSource> {
        Some(events::Tracker::source())
    }

    fn object_lookup(&self) -> Option<ObjectLookup> {
        Some(events::Tracker::lookup)
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            Box::new(session::SessionProcessor),
            Box::new(world::WorldProcessor),
            Box::new(social::SocialProcessor),
            Box::new(level::LevelProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(mob::MobProcessor),
            Box::new(inventory::InventoryProcessor),
            Box::new(combat::CombatProcessor),
            Box::new(projectile::ProjectileProcessor),
            Box::new(effect::EffectProcessor),
            Box::new(item::ItemProcessor),
            Box::new(object::ObjectProcessor),
            Box::new(ability::AbilityProcessor),
            Box::new(party::PartyProcessor),
            Box::new(settlement::SettlementProcessor),
            Box::new(container::ContainerProcessor),
            Box::new(quest::QuestProcessor),
            Box::new(stats::StatsProcessor),
            Box::new(events::ObservationProcessor),
        ]
    }
}
