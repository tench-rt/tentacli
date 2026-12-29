//! TUI preferences belong to the user profile, independently of the game or recording.

use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    Default,
    HighContrast,
    Monochrome,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub theme: Theme,
    pub additional_markers: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hex {
    pub highlight_markers: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Observer {
    pub highlight_duration_ms: u32,
    pub highlight_animation: bool,
    pub change_markers: bool,
}

impl Default for Observer {
    fn default() -> Self {
        Self {
            highlight_duration_ms: 3000,
            highlight_animation: true,
            change_markers: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub adaptive: bool,
    pub show_hex: bool,
    pub show_stats: bool,
    #[serde(deserialize_with = "log_width")]
    pub log_width_percent: u8,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            adaptive: true,
            show_hex: true,
            show_stats: true,
            log_width_percent: 40,
        }
    }
}

fn log_width<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u8, D::Error> {
    match u8::deserialize(input)? {
        width @ 1..=99 => Ok(width),
        _ => Err(serde::de::Error::custom(
            "log_width_percent must be between 1 and 99",
        )),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub general: General,
    pub hex: Hex,
    pub object_observer: Observer,
    pub layout: Layout,
}

impl Settings {
    pub fn write(self, path: &Path) -> anyhow::Result<()> {
        let contents = toml::to_string_pretty(&self)?;
        let parent = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        // A failed save must leave the last usable profile intact, including on Windows.
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(contents.as_bytes())?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }
}

#[derive(Default)]
pub struct SettingsFile {
    pub path: PathBuf,
    pub saved: Settings,
    pub warning: Option<String>,
}

impl SettingsFile {
    pub fn load() -> Self {
        let path = Self::location(
            std::env::var_os("TENTACLI_CONFIG_DIR").map(PathBuf::from),
            dirs_next::config_dir().map(|dir| dir.join(env!("CARGO_PKG_NAME"))),
            &std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        );
        Self::read(path)
    }

    fn location(profile: Option<PathBuf>, user: Option<PathBuf>, cwd: &Path) -> PathBuf {
        // Keep writes in the explicitly chosen profile, even on its first run.
        if let Some(profile) = profile {
            return profile.join("tui.toml");
        }
        let local = cwd.join("tui.toml");
        match user.map(|dir| dir.join("tui.toml")) {
            Some(path) if path.exists() || !local.is_file() => path,
            _ => local,
        }
    }

    pub fn read(path: PathBuf) -> Self {
        let mut file = Self {
            path,
            ..Self::default()
        };
        match std::fs::read_to_string(&file.path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(settings) => file.saved = settings,
                Err(error) => {
                    let line = error.span().map_or_else(String::new, |span| {
                        let number = text.as_bytes()[..span.start]
                            .iter()
                            .filter(|&&b| b == b'\n')
                            .count()
                            + 1;
                        format!(" at line {number}")
                    });
                    file.warning = Some(format!("Invalid tui.toml{line} · {}", error.message()));
                }
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => file.warning = Some(format!("Cannot read tui.toml · {error}")),
        }
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn settings_location_uses_the_selected_profile_or_existing_local_file() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let profile = base.join("profile");
        let user = base.join("user");
        let path = user.join("tui.toml");
        let local = base.join("tui.toml");
        assert_eq!(SettingsFile::location(None, Some(user.clone()), base), path);
        assert_eq!(SettingsFile::location(None, None, base), local);
        assert_eq!(SettingsFile::read(path.clone()).saved, Settings::default());
        assert!(!user.exists());
        fs::write(&local, "").unwrap();
        assert_eq!(
            SettingsFile::location(None, Some(user.clone()), base),
            local
        );
        Settings::default().write(&path).unwrap();
        assert_eq!(SettingsFile::location(None, Some(user.clone()), base), path);
        assert_eq!(
            SettingsFile::location(Some(profile.clone()), Some(user), base),
            profile.join("tui.toml")
        );
        assert!(!profile.exists());
    }

    #[test]
    fn settings_manual_profiles_round_trip_and_invalid_input_is_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tui.toml");
        fs::write(
            &path,
            "[general]\ntheme = 'monochrome'\n[object_observer]\nhighlight_duration_ms = 4750",
        )
        .unwrap();
        let config = SettingsFile::read(path.clone());
        assert!(config.warning.is_none());
        assert_eq!(config.saved.general.theme, Theme::Monochrome);
        assert_eq!(config.saved.object_observer.highlight_duration_ms, 4750);
        assert_eq!(config.saved.layout, Layout::default());
        assert!(config.saved.object_observer.highlight_animation);
        assert!(!config.saved.general.additional_markers);
        config.saved.write(&path).unwrap();
        assert_eq!(SettingsFile::read(path.clone()).saved, config.saved);
        fs::write(&path, "[layout]\nshow_hex = false\nlog_width_percent = 43").unwrap();
        let config = SettingsFile::read(path.clone());
        assert!(config.warning.is_none());
        assert_eq!(config.saved.layout.log_width_percent, 43);
        assert!(config.saved.layout.adaptive && config.saved.layout.show_stats);
        assert!(!config.saved.layout.show_hex);
        config.saved.write(&path).unwrap();
        assert_eq!(SettingsFile::read(path.clone()).saved, config.saved);
        for bad in [
            "[general",
            "[general]\ntheme = 'neon'",
            "[object_observer]\nhighlight_duration_ms = -1",
            "[hex]\nhighlight_marker = true",
            "[layout]\nlog_width_percent = 0",
            "[layout]\nlog_width_percent = 100",
        ] {
            fs::write(&path, bad).unwrap();
            let config = SettingsFile::read(path.clone());
            assert!(config.warning.unwrap().contains("Invalid tui.toml"));
            assert_eq!(config.saved, Settings::default());
            assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        }
    }
}
