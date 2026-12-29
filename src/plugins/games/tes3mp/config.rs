use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::io::Read;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub data_dir: PathBuf,
    pub content: Vec<String>,
}

impl Connection {
    pub(super) fn address(&self) -> Result<SocketAddrV4> {
        // Only IPv4 addresses can be advertised by this CrabNet transport.
        let addr = match self.host.strip_prefix("localhost:") {
            Some(port) => SocketAddrV4::new(Ipv4Addr::LOCALHOST, port.parse()?),
            None => self
                .host
                .parse()
                .context("Expected an IPv4 address and port for TES3MP")?,
        };
        ensure!(addr.port() != 0, "Invalid TES3MP port");
        Ok(addr)
    }

    pub(super) fn checksums(&self) -> Result<Vec<(String, u32)>> {
        // PacketSystemHandshake caps both strings at 256 encoded bytes.
        ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 256 && !self.name.contains('\0'),
            "Expected a TES3MP observer name of 1–256 bytes"
        );
        let dir = if self.data_dir.as_os_str().is_empty() {
            std::env::var_os("TES3MP_DATA_DIR").map(PathBuf::from)
                .context("Set TES3MP_DATA_DIR or connection.data_dir to Morrowind's Data Files directory")?
        } else {
            self.data_dir.clone()
        };
        // PacketPreInit.hpp limits the manifest to 1000 names of at most 256 bytes.
        ensure!(
            (1..=1000).contains(&self.content.len()),
            "Invalid TES3MP content file count"
        );
        let mut buf = vec![0; 64 * 1024];
        self.content
            .iter()
            .map(|name| {
                ensure!(
                    !name.is_empty()
                        && name.len() <= 256
                        && !name.contains(['/', '\\', '\0'])
                        && name != "."
                        && name != "..",
                    "Expected a content file name, got {name:?}"
                );
                let path = dir.join(name);
                let mut file = std::fs::File::open(&path)
                    .with_context(|| format!("Opening {}", path.display()))?;
                let mut crc = crc32fast::Hasher::new();
                loop {
                    let read = file.read(&mut buf)?;
                    if read == 0 {
                        break;
                    }
                    crc.update(&buf[..read]);
                }
                Ok((name.clone(), crc.finalize()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_uses_the_installed_files_in_load_order() -> Result<()> {
        let cfg: Config = toml::from_str(include_str!("connection.toml"))?;
        let mut conn = cfg.connection;
        assert_eq!(conn.address()?.to_string(), "127.0.0.1:25565");
        let dir = tempfile::tempdir()?;
        conn.data_dir = dir.path().to_owned();
        conn.content = vec!["B.esm".into(), "A.esp".into()];
        std::fs::write(dir.path().join("B.esm"), b"123456789")?;
        assert!(conn.checksums().is_err());
        std::fs::write(dir.path().join("A.esp"), b"")?;
        assert_eq!(
            conn.checksums()?,
            [("B.esm".to_owned(), 0xcbf43926), ("A.esp".to_owned(), 0)]
        );
        conn.content[0] = "../B.esm".into();
        assert!(conn.checksums().is_err());
        Ok(())
    }
}
