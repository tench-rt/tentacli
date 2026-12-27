use anyhow::{Result, ensure};
use serde::Deserialize;
use std::path::PathBuf;

use crate::client::{ConfigParser, ServerLabel, SessionProfile};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Temporary,
    Persistent,
    Memory,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub mode: Mode,
    pub memory_mib: usize,
    pub disk_mib: u64,
    pub directory: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Temporary,
            memory_mib: 128,
            disk_mib: 512,
            directory: ".".into(),
        }
    }
}

impl Settings {
    pub fn load() -> Result<Self> {
        let config: Self =
            ConfigParser::parse_optional("recording/recording.toml")?.unwrap_or_default();
        ensure!(
            (1..=usize::MAX / (1024 * 1024)).contains(&config.memory_mib),
            "Invalid recording memory_mib"
        );
        ensure!(
            config.disk_mib > 0 && config.disk_mib <= u64::MAX / (1024 * 1024),
            "Invalid recording disk_mib"
        );
        Ok(config)
    }

    pub fn memory_bytes(&self) -> usize {
        self.memory_mib * 1024 * 1024
    }

    pub fn disk_bytes(&self) -> u64 {
        self.disk_mib * 1024 * 1024
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    pub start_at: Option<String>,
    pub exclude: Vec<String>,
}

impl Filter {
    pub fn load(label: ServerLabel, profile: &SessionProfile) -> Result<Self> {
        #[derive(Default, Deserialize)]
        struct Config {
            #[serde(default)]
            recording: Filter,
        }
        let mut filter = if profile.config.is_empty() {
            Self::default()
        } else {
            ConfigParser::parse_optional::<Config, _>(profile.config)?
                .unwrap_or_default()
                .recording
        };
        if let Some(start) = filter.start_at.as_deref() {
            ensure!(
                !start.trim().is_empty(),
                "Empty recording.start_at for {label}"
            );
        }
        filter
            .start_at
            .get_or_insert_with(|| profile.start_at.into());
        ensure!(
            !filter
                .exclude
                .iter()
                .any(|name| Some(name) == filter.start_at.as_ref()),
            "Cannot exclude the recording start packet for {label}"
        );
        Ok(filter)
    }
}
