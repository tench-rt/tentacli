use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    pub identity_file: Option<PathBuf>,
}

impl Connection {
    pub(super) fn address(&self) -> Result<SocketAddr> {
        let host = self
            .host
            .strip_prefix("localhost:")
            .map(|port| format!("127.0.0.1:{port}"))
            .unwrap_or_else(|| self.host.clone());
        let address: SocketAddr = host
            .parse()
            .context("Expected an IP address and port for Necesse")?;
        // The shared UDP transport binds an IPv4 socket.
        ensure!(
            address.is_ipv4(),
            "Necesse requires an IPv4 address or localhost"
        );
        ensure!(address.port() != 0, "Invalid Necesse server port");
        Ok(address)
    }

    pub(super) fn identity(&self) -> Result<u64> {
        // GameUtils.isValidPlayerName measures Java UTF-16 code units.
        ensure!(
            !self.name.trim().is_empty()
                && self.name.encode_utf16().count() <= 30
                && self.name.chars().all(|c| c.is_alphanumeric() || c == ' '),
            "Necesse names accept up to 30 letters, numbers and spaces"
        );
        let file = match &self.identity_file {
            Some(path) => path.clone(),
            None => dirs_next::data_local_dir()
                .context("No local data directory for Necesse")?
                .join("tentacli")
                .join("necesse")
                .join(self.address()?.to_string().replace(':', "_"))
                .join(format!("observer-{}.id", self.name)),
        };
        // DesktopPlatform uses a persistent 64-bit identity. A fresh value on
        // every launch would collide with the observer's own saved name.
        if !file.try_exists()? {
            let parent = file
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| std::path::Path::new("."));
            std::fs::create_dir_all(parent)?;
            let mut slot = tempfile::NamedTempFile::new_in(parent)?;
            // PacketConnectRequest reserves 1..=500 for development.
            writeln!(slot, "{}", rand::random_range(501..=i64::MAX))?;
            if let Err(e) = slot.persist_noclobber(&file)
                && e.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.error.into());
            }
        }
        let id = std::fs::read_to_string(&file)
            .with_context(|| format!("Reading {}", file.display()))?
            .trim()
            .parse::<i64>()?;
        ensure!(id > 500, "Invalid Necesse observer identity");
        Ok(id as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_the_server_character_without_overwriting_an_existing_identity() -> Result<()> {
        let mut cfg: Config = toml::from_str(include_str!("connection.toml"))?;
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("client/observer.id");
        cfg.connection.identity_file = Some(path.clone());
        assert_eq!(cfg.connection.address()?, "127.0.0.1:14159".parse()?);
        let id = cfg.connection.identity()?;
        assert!(id > 500);
        assert_eq!(cfg.connection.identity()?, id);
        std::fs::write(&path, "broken")?;
        assert!(cfg.connection.identity().is_err());
        assert_eq!(std::fs::read_to_string(path)?, "broken");
        cfg.connection.name = "../invalid".to_owned();
        assert!(cfg.connection.identity().is_err());
        Ok(())
    }
}
