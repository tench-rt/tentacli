use serde::Deserialize;
use std::path::PathBuf;
use std::time::Duration;

use crate::client::{ConfigParser, ReconnectPolicy};

#[derive(Deserialize)]
pub struct Connection {
    pub host: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "client_guid")]
    pub guid: String,
}

fn client_guid() -> String {
    // Keep an independent OpenArena identity across reconnects in this run.
    format!("{:032X}", rand::random::<u128>())
}

#[derive(Deserialize)]
pub struct Game {
    pub name: String,
    pub protocol: u16,
    pub legacy: bool,
    pub pak_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OnMissing {
    Free,
    #[default]
    Random,
}

#[derive(Deserialize)]
pub struct Target {
    pub map: String,
    pub nickname: String,
    pub on_missing: Option<OnMissing>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Spectator {
    pub follow: bool,
    pub nickname: Option<String>,
    pub on_missing: OnMissing,
    pub switch_interval_secs: Option<u32>,
    pub targets: Vec<Target>,
}

impl Spectator {
    fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.switch_interval_secs
                .is_none_or(|n| (1..=u32::MAX / 1000).contains(&n)),
            "OpenArena spectator switch_interval_secs must be positive and fit in milliseconds"
        );
        let valid_name = |s: &str| !super::world::plain(s).trim().is_empty();
        anyhow::ensure!(
            self.nickname.as_deref().is_none_or(valid_name),
            "OpenArena spectator nickname cannot be blank"
        );
        for (index, target) in self.targets.iter().enumerate() {
            let map = target.map.trim();
            anyhow::ensure!(
                !map.is_empty() && valid_name(&target.nickname),
                "OpenArena spectator targets require a map and a nickname"
            );
            anyhow::ensure!(
                !self.targets[..index]
                    .iter()
                    .any(|other| other.map.trim().eq_ignore_ascii_case(map)),
                "Duplicate OpenArena spectator target for map {map}"
            );
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Reconnect {
    pub initialization_timeout_secs: u64,
    pub read_timeout_secs: u64,
}

impl Default for Reconnect {
    fn default() -> Self {
        Self {
            initialization_timeout_secs: 15,
            read_timeout_secs: 10,
        }
    }
}

impl Reconnect {
    pub fn policy(&self) -> ReconnectPolicy {
        ReconnectPolicy {
            initialization_timeout: Some(Duration::from_secs(self.initialization_timeout_secs)),
            read_timeout: Some(Duration::from_secs(self.read_timeout_secs)),
            ..Default::default()
        }
    }
}

#[derive(Deserialize)]
pub struct Config {
    pub connection: Connection,
    pub game: Game,
    #[serde(default)]
    pub spectator: Spectator,
    #[serde(default)]
    pub reconnect: Reconnect,
}

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        let config: Self = ConfigParser::parse_from_file("openarena/connection.toml")?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.connection.host.trim().is_empty(),
            "Missing OpenArena server address"
        );
        anyhow::ensure!(
            self.connection.guid.len() == 32
                && self.connection.guid.bytes().all(|b| b.is_ascii_hexdigit()),
            "OpenArena client GUID must be 32 hexadecimal digits"
        );
        // Userinfo is a backslash-delimited list inside a quoted connect command.
        let valid = |value: &str| {
            value
                .bytes()
                .all(|b| (b' '..=b'~').contains(&b) && !matches!(b, b'\\' | b'"' | b';' | b'%'))
        };
        let name = &self.game.name;
        anyhow::ensure!(
            !name.trim().is_empty() && name.len() < 32 && valid(name),
            "OpenArena name must be 1–31 printable ASCII bytes without userinfo delimiters"
        );
        let password = &self.connection.password;
        anyhow::ensure!(
            password.len() < 256 && valid(password),
            "Invalid OpenArena password length or userinfo delimiter"
        );
        anyhow::ensure!(
            self.game.protocol == 71 || (self.game.protocol == 68 && self.game.legacy),
            "Use OpenArena 71, ioquake3 71 or Quake III 68 (legacy)"
        );
        anyhow::ensure!(
            self.reconnect.initialization_timeout_secs > 0 && self.reconnect.read_timeout_secs > 0,
            "OpenArena timeouts must be positive"
        );
        self.spectator.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_config_and_invalid_userinfo() {
        let mut cfg: Config = toml::from_str(include_str!("connection.toml")).unwrap();
        cfg.validate().unwrap();
        assert!(cfg.game.legacy);
        assert_eq!(cfg.game.protocol, 71);
        assert_eq!(
            cfg.reconnect.policy().read_timeout,
            Some(Duration::from_secs(10))
        );
        for name in [
            "",
            "  ",
            "user\\team\\red",
            "guest\"",
            "name;quit",
            "line\nbreak",
        ] {
            cfg.game.name = name.to_owned();
            assert!(cfg.validate().is_err());
        }
        cfg.game.name = "Observer".into();
        cfg.connection.password = "pass\\team\\red".into();
        assert!(cfg.validate().is_err());
        cfg.connection.password.clear();
        cfg.connection.guid = "invalid".into();
        assert!(cfg.validate().is_err());
        cfg.connection.guid = client_guid();
        cfg.game.protocol = 68;
        cfg.validate().unwrap();
        cfg.game.legacy = false;
        assert!(cfg.validate().is_err());
    }
}
