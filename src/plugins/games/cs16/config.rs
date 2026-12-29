use anyhow::{Result, ensure};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

impl Config {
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
            "Use 1-31 printable ASCII bytes without userinfo delimiters for the HLTV name"
        );
        ensure!(
            c.password.len() <= 63 && valid(&c.password),
            "Invalid HLTV password"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
