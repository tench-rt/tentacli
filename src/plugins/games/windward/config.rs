use anyhow::ensure;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Spectator,
    Player,
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    pub zone: Option<i32>,
    #[serde(default)]
    pub mode: Mode,
    pub faction: Option<i32>,
}

impl Config {
    pub(super) fn validate(&self) -> anyhow::Result<()> {
        let connection = &self.connection;
        ensure!(
            !connection.host.trim().is_empty(),
            "Missing Windward server address"
        );
        validate_name(&connection.name)?;
        ensure!(
            connection.zone.is_none_or(|id| id >= 0),
            "Negative channel IDs can create new Windward instances"
        );
        // Stock ZoneData has eight slots. Slot zero belongs to pirates.
        ensure!(
            connection.faction.is_none_or(|id| (1..=7).contains(&id)),
            "Choose a Windward faction between 1 and 7"
        );
        Ok(())
    }
}

pub(super) fn validate_name(name: &str) -> anyhow::Result<()> {
    // Local limit for readable names in the TNet player list and TEN header.
    ensure!(
        !name.trim().is_empty() && name.len() <= 64 && !name.chars().any(char::is_control),
        "Use a Windward name of 1–64 UTF-8 bytes"
    );
    Ok(())
}
