use anyhow::{Context, ensure};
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

// Steam build 1897873, resources.assets, Config/Factions/Fac1 has
// RGBA (1, 0, 0, 1). The matching Localization entry is Valiant.
pub const VALIANT: i32 = 1;

fn default_faction() -> i32 {
    VALIANT
}

// Runtime choices belong to this client and survive reconnects. Neither
// the TOML profile nor another client using it should inherit CLI overrides.
#[derive(Default)]
pub struct LaunchOptions {
    mode: Option<Mode>,
    faction: Option<i32>,
}

impl LaunchOptions {
    pub fn set_mode(&mut self, value: &str) -> anyhow::Result<()> {
        ensure!(self.mode.is_none(), "Specify --mode once");
        self.mode = Some(match value {
            "player" => Mode::Player,
            "spectator" => Mode::Spectator,
            _ => anyhow::bail!("Expected --mode player or --mode spectator"),
        });
        Ok(())
    }

    pub fn set_faction(&mut self, value: &str) -> anyhow::Result<()> {
        ensure!(self.faction.is_none(), "Specify --faction once");
        let id = value
            .parse()
            .context("Expected an integer after --faction")?;
        validate_faction(id)?;
        self.faction = Some(id);
        Ok(())
    }

    pub(super) fn apply(&self, connection: &mut Connection) {
        if let Some(mode) = self.mode {
            connection.mode = mode;
        }
        if let Some(faction) = self.faction {
            connection.faction = faction;
        }
    }
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    pub zone: Option<i32>,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default = "default_faction")]
    pub faction: i32,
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
        validate_faction(connection.faction)
    }
}

fn validate_faction(id: i32) -> anyhow::Result<()> {
    // ZoneData reserves eight slots. The stock Config defines Fac0
    // (pirates) and six named factions. Slot 7 has no stock faction.
    ensure!(
        (1..=6).contains(&id),
        "Choose a Windward faction between 1 and 6"
    );
    Ok(())
}

pub(super) fn validate_name(name: &str) -> anyhow::Result<()> {
    // Local limit for readable names in the TNet player list and TEN header.
    ensure!(
        !name.trim().is_empty() && name.len() <= 64 && !name.chars().any(char::is_control),
        "Use a Windward name of 1–64 UTF-8 bytes"
    );
    Ok(())
}
