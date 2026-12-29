//! Morrowind multiplayer observer for TES3MP 0.8.1.

mod activity;
mod actor;
mod combat;
pub mod config;
mod decode;
mod events;
#[cfg(test)]
pub(crate) mod fixtures;
mod network;
mod object;
pub mod opcodes;
mod player;
mod system;
#[cfg(test)]
mod tests;
mod transport;
mod wire;
mod world;

use crate::client::prelude::*;
use std::sync::OnceLock;

pub const PLUGIN_LABEL: &str = "tes3mp";
const CONFIG: &str = "tes3mp/connection.toml";

#[derive(Default)]
pub struct Tes3mpPlugin {
    config: OnceLock<config::Config>,
}

impl Tes3mpPlugin {
    pub fn new(config: config::Config) -> Self {
        Self {
            config: OnceLock::from(config),
        }
    }

    fn connection(&self) -> anyhow::Result<&config::Connection> {
        if let Some(config) = self.config.get() {
            return Ok(&config.connection);
        }
        let config = ConfigParser::parse_from_file(CONFIG)?;
        Ok(&self.config.get_or_init(|| config).connection)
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

    fn activity_source(&self) -> Option<ActivitySource> {
        Some(activity::collect)
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![
            Box::new(system::SystemProcessor),
            Box::new(player::PlayerProcessor),
            Box::new(actor::ActorProcessor),
            Box::new(object::ObjectProcessor),
            Box::new(world::WorldStateProcessor),
            Box::new(events::EventProcessor),
        ]
    }
}
