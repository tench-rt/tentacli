use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    #[serde(default = "identity_file")]
    pub identity_file: std::path::PathBuf,
}

fn identity_file() -> std::path::PathBuf {
    "files/mindustry.id".into()
}

impl Config {
    pub(super) fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.connection.host.trim().is_empty(),
            "Missing Mindustry host"
        );
        let name = &self.connection.name;
        // Local display-name budget for the observer, measured in UTF-8 bytes.
        anyhow::ensure!(
            !name.trim().is_empty() && name.len() <= 40,
            "Use a Mindustry name of 1–40 UTF-8 bytes"
        );
        Ok(())
    }
}
