use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use crate::client::{ConfigParser, CtxMap, ReconnectPolicy};

#[derive(Deserialize)]
pub struct Connection {
    pub host: String,
    pub account_name: String,
    pub password: String,
    pub game_host: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Game {
    pub name: String,
    pub version: [u8; 4],
    pub my_ip: Ipv4Addr,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Common {
    pub create_character_if_empty: bool,
    pub new_character_name: Option<String>,
    pub compression: bool,
    pub ping_interval_secs: u64,
}

impl Default for Common {
    fn default() -> Self {
        Self {
            create_character_if_empty: false,
            new_character_name: None,
            compression: true,
            ping_interval_secs: 30,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Autoselect {
    pub shard_name: String,
    pub character_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Reconnect {
    pub initialization_timeout_secs: u64,
}

impl Default for Reconnect {
    fn default() -> Self {
        Self {
            initialization_timeout_secs: 30,
        }
    }
}

impl Reconnect {
    pub(super) fn policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(self.initialization_timeout_secs)),
            ..Default::default()
        }
    }
}

#[derive(Deserialize)]
pub struct Config {
    pub connection: Connection,
    pub game: Game,
    #[serde(default)]
    pub common: Common,
    #[serde(default)]
    pub autoselect: Autoselect,
    #[serde(default)]
    pub reconnect: Reconnect,
    #[serde(default, deserialize_with = "packet_lengths")]
    pub packet_lengths: HashMap<u8, u16>,
}

fn packet_lengths<'de, D>(deserializer: D) -> Result<HashMap<u8, u16>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;

    let entries = HashMap::<String, u16>::deserialize(deserializer)?;
    let mut lengths = HashMap::new();
    for (key, size) in entries {
        let id = u8::from_str_radix(key.trim_start_matches("0x"), 16)
            .map_err(|_| D::Error::custom("Expected a hexadecimal UO opcode"))?;
        if lengths.insert(id, size).is_some() {
            return Err(D::Error::custom("Duplicate UO opcode"));
        }
    }
    Ok(lengths)
}

impl Config {
    pub(super) fn shared(context: &CtxMap) -> anyhow::Result<&Arc<Self>> {
        context
            .get::<Arc<Self>>()
            .ok_or_else(|| anyhow::anyhow!("Missing UO config"))
    }

    pub(super) fn get(context: &CtxMap) -> anyhow::Result<&Self> {
        Ok(Self::shared(context)?)
    }

    pub(super) fn load() -> anyhow::Result<Self> {
        let config: Self = ConfigParser::parse_from_file("uo/connection.toml")?;
        config.validate()?;
        Ok(config)
    }

    pub(super) fn validate(&self) -> anyhow::Result<()> {
        for (field, value) in [
            ("account_name", &self.connection.account_name),
            ("password", &self.connection.password),
        ] {
            anyhow::ensure!(
                (1..=30).contains(&value.len()) && value.is_ascii() && !value.contains('\0'),
                "UO {field} must contain 1 to 30 non-NUL ASCII bytes"
            );
        }
        anyhow::ensure!(!self.game.my_ip.is_unspecified(), "UO seed cannot be zero");
        if self.common.create_character_if_empty {
            let name = self
                .common
                .new_character_name
                .as_deref()
                .unwrap_or_default();
            anyhow::ensure!(
                (2..=16).contains(&name.len())
                    && name.trim() == name
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphabetic() || b" -.'".contains(&b)),
                "Set a valid UO new_character_name (2 to 16 characters)"
            );
        }
        anyhow::ensure!(
            self.reconnect.initialization_timeout_secs > 0,
            "UO initialization timeout must be positive"
        );
        Regex::new(&self.autoselect.shard_name)?;
        Regex::new(&self.autoselect.character_name)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_config_and_custom_lengths() {
        let mut cfg: Config = toml::from_str(concat!(
            include_str!("connection.toml"),
            "\n[packet_lengths]\n\"0xFA\" = 6\n\"FB\" = 0"
        ))
        .unwrap();
        cfg.validate().unwrap();
        assert_eq!(cfg.packet_lengths[&0xFA], 6);
        assert_eq!(cfg.packet_lengths[&0xFB], 0);
        cfg.connection.password = "a".repeat(31);
        assert!(cfg.validate().is_err());
        cfg.connection.password = "a\0b".into();
        assert!(cfg.validate().is_err());
        cfg.connection.password = "ok".into();
        cfg.autoselect.character_name = "[".into();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn creation_requires_an_explicit_valid_name() {
        let mut cfg: Config = toml::from_str(include_str!("connection.toml")).unwrap();
        assert!(!cfg.common.create_character_if_empty);
        cfg.common.create_character_if_empty = true;
        assert!(cfg.validate().is_err());
        for name in ["", " new", "A\0B", "012345", "TooLongForACharacter"] {
            cfg.common.new_character_name = Some(name.into());
            assert!(cfg.validate().is_err());
        }
        cfg.common.new_character_name = Some("Scout".into());
        cfg.validate().unwrap();
    }

    #[test]
    fn custom_lengths_reject_invalid_or_duplicate_opcodes() {
        for entries in ["FF = 0\n0xff = 1", "100 = 1", "invalid = 1", "FF = 65536"] {
            let toml = format!(
                "{}\n[packet_lengths]\n{entries}",
                include_str!("connection.toml")
            );
            assert!(toml::from_str::<Config>(&toml).is_err());
        }
    }
}
