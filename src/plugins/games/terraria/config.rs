use anyhow::ensure;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Config {
    pub connection: Connection,
}

#[derive(Clone, Deserialize)]
pub struct Connection {
    pub host: String,
    pub name: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub journey: bool,
}

impl Config {
    pub(super) fn validate(&self) -> anyhow::Result<()> {
        ensure!(
            !self.connection.host.trim().is_empty(),
            "Missing Terraria host"
        );
        let name = &self.connection.name;
        // MessageBuffer.GetData checks Player.nameLen against .NET String.Length.
        ensure!(
            !name.trim().is_empty()
                && name.encode_utf16().count() <= 20
                && !name.chars().any(char::is_control),
            "Use a Terraria name of 1–20 UTF-16 code units"
        );
        Ok(())
    }
}
