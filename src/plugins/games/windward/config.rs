use anyhow::ensure;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    pub zone: Option<i32>,
}

impl Config {
    pub(super) fn validate(&self) -> anyhow::Result<()> {
        let connection = &self.connection;
        ensure!(
            !connection.host.trim().is_empty(),
            "Missing Windward server address"
        );
        // Local limit for a readable spectator name in TNet's player list.
        let name = &connection.name;
        ensure!(
            !name.trim().is_empty() && name.len() <= 64 && !name.chars().any(char::is_control),
            "Use a Windward name of 1–64 UTF-8 bytes"
        );
        ensure!(
            connection.zone.is_none_or(|id| id >= 0),
            "Negative channel IDs can create new Windward instances"
        );
        Ok(())
    }
}
