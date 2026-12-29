use anyhow::{Result, ensure};
use serde::Deserialize;
use std::net::ToSocketAddrs;

/// Existing profiles connect as an HLTV proxy. A playing team requires
/// a normal GoldSrc client and the signed-in user's Steam session.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Team {
    #[default]
    #[serde(alias = "hltv")]
    Spectator,
    #[serde(alias = "CT")]
    Ct,
    #[serde(alias = "T")]
    T,
}

impl Team {
    pub fn is_player(self) -> bool {
        self != Self::Spectator
    }
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub team: Team,
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

impl Config {
    pub(super) fn prepared(mut self) -> Result<Self> {
        self.validate()?;
        if self.connection.team.is_player() {
            // Give Steam the same IPv4 endpoint as the connected UDP
            // socket, including when a DNS name has multiple records.
            self.connection.host = self
                .connection
                .host
                .to_socket_addrs()?
                .find(|addr| addr.is_ipv4())
                .ok_or_else(|| anyhow::anyhow!("The CS 1.6 server needs an IPv4 address"))?
                .to_string();
        }
        Ok(self)
    }

    pub fn validate(&self) -> Result<()> {
        let c = &self.connection;
        ensure!(!c.host.trim().is_empty(), "Missing CS 1.6 server address");
        // GoldSrc userinfo is a backslash-separated list inside a quoted command.
        let valid = |s: &str| {
            s.bytes()
                .all(|b| (32..127).contains(&b) && !matches!(b, b'\\' | b'"' | b';' | b'%'))
        };
        ensure!(
            !c.name.trim().is_empty() && c.name.len() < 32 && valid(&c.name),
            "Use 1-31 printable ASCII bytes without userinfo delimiters for the CS 1.6 name"
        );
        ensure!(
            c.password.len() <= 63 && valid(&c.password),
            "Invalid CS 1.6 server password"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs16_team_is_opt_in_and_invalid_values_fail_closed() -> Result<()> {
        let profile = "[connection]\nhost = '127.0.0.1:27015'\nname = 'Observer'\n";
        assert_eq!(
            toml::from_str::<Config>(profile)?.connection.team,
            Team::Spectator
        );
        for (value, team) in [
            ("spectator", Team::Spectator),
            ("hltv", Team::Spectator),
            ("t", Team::T),
            ("T", Team::T),
            ("ct", Team::Ct),
            ("CT", Team::Ct),
        ] {
            let cfg: Config = toml::from_str(&format!("{profile}team = '{value}'"))?;
            assert_eq!(cfg.connection.team, team);
        }
        assert!(toml::from_str::<Config>(&format!("{profile}team = 'auto'")).is_err());
        Ok(())
    }

    #[test]
    fn sample_profile_and_userinfo_boundaries() -> Result<()> {
        let mut cfg: Config = toml::from_str(include_str!("connection.toml"))?;
        cfg.validate()?;
        cfg.connection.password = "pass\\name\\someone".into();
        assert!(cfg.validate().is_err());
        cfg.connection.password.clear();
        cfg.connection.name = "x\";quit\n".into();
        assert!(cfg.validate().is_err());
        Ok(())
    }
}
