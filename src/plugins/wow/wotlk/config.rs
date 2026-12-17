use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Connection {
    pub host: String,
    pub account_name: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct Common {
    pub create_character_if_empty: bool,
}

#[derive(Debug, Deserialize)]
pub struct Autoselect {
    pub realm_name: String,
    pub character_name: String,
}

#[derive(Debug, Deserialize)]
pub struct Game {
    pub name: String,
    pub version: [u8; 3],
    pub build: u16,
    pub platform: String,
    pub os: String,
    pub locale: String,
    pub my_ip: String,
    pub timezone: u32,
}

#[derive(Debug, Deserialize)]
pub struct Config {
    pub connection: Option<Connection>,
    #[serde(default)]
    pub reconnect: Reconnect,
    pub game: Option<Game>,
    pub common: Option<Common>,
    pub autoselect: Option<Autoselect>,
}

#[derive(Debug, Deserialize)]
#[serde(default)]
pub struct Reconnect {
    pub max_invalid_proof_retries: u32,
    pub max_already_online_retries: u32,
    pub db_busy_delay_secs: u64,
    pub initialization_timeout_secs: u64,
}

impl Default for Reconnect {
    fn default() -> Self {
        Self {
            max_invalid_proof_retries: 3,
            max_already_online_retries: 3,
            db_busy_delay_secs: 60,
            initialization_timeout_secs: 30,
        }
    }
}

impl Reconnect {
    pub(super) fn load() -> Self {
        crate::client::ConfigParser::parse_from_file::<Config, _>("wow/wotlk/connection.toml")
            .map(|config| config.reconnect)
            .unwrap_or_default()
    }

    pub(super) fn policy(&self) -> crate::client::ReconnectPolicy {
        crate::client::ReconnectPolicy {
            initialization_timeout: Some(std::time::Duration::from_secs(
                self.initialization_timeout_secs,
            )),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_and_partial_reconnect_configs_use_defaults() {
        let cfg: Config = toml::from_str("").unwrap();
        assert_eq!(cfg.reconnect.max_invalid_proof_retries, 3);
        let cfg: Config = toml::from_str(
            "[reconnect]\nmax_invalid_proof_retries = 0\ninitialization_timeout_secs = 50",
        )
        .unwrap();
        assert_eq!(cfg.reconnect.max_invalid_proof_retries, 0);
        assert_eq!(cfg.reconnect.max_already_online_retries, 3);
        assert_eq!(
            cfg.reconnect.policy().initialization_timeout,
            Some(std::time::Duration::from_secs(50))
        );
    }
}
