use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const APP_CONFIG_DIR: &str = "aether";
pub const CONFIG_FILENAME: &str = "config.json";

/// Persistent application preferences. Only the last selected music root is stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub last_root: Option<PathBuf>,
}

/// Returns the standard per-user configuration path:
/// `%APPDATA%\aether\config.json` on Windows;
/// `$XDG_CONFIG_HOME/aether/config.json` or `~/.config/aether/config.json`
/// elsewhere.
#[cfg(target_os = "windows")]
pub fn config_path() -> Option<PathBuf> {
    let base = env::var_os("APPDATA").filter(|value| !value.is_empty())?;
    Some(PathBuf::from(base).join(APP_CONFIG_DIR).join(CONFIG_FILENAME))
}

/// Returns the standard per-user Linux configuration path:
/// `$XDG_CONFIG_HOME/aether/config.json` or `~/.config/aether/config.json`.
#[cfg(not(target_os = "windows"))]
pub fn config_path() -> Option<PathBuf> {
    let base = match env::var_os("XDG_CONFIG_HOME") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => match env::var_os("HOME") {
            Some(home) if !home.is_empty() => PathBuf::from(home).join(".config"),
            _ => return None,
        },
    };
    Some(base.join(APP_CONFIG_DIR).join(CONFIG_FILENAME))
}

pub fn load_config() -> Config {
    let Some(path) = config_path() else {
        tracing::warn!("could not determine configuration directory; using defaults");
        return Config::default();
    };
    match load_config_from(&path) {
        Ok(config) => config,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "could not load configuration; using defaults");
            Config::default()
        }
    }
}

pub fn load_config_from(path: &Path) -> Result<Config, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("invalid configuration file {}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(format!(
            "could not read configuration file {}: {error}",
            path.display()
        )),
    }
}

pub fn save_config(config: &Config) -> Result<(), String> {
    let path = config_path().ok_or_else(|| {
        "could not determine configuration directory (XDG_CONFIG_HOME/HOME not set)".to_string()
    })?;
    save_config_to(&path, config)
}

pub fn save_config_to(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "could not create configuration directory {}: {error}",
                parent.display()
            )
        })?;
    }
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|error| format!("could not serialize configuration: {error}"))?;
    fs::write(path, bytes)
        .map_err(|error| format!("could not write configuration {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{Config, load_config_from, save_config_to};

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "aether-config-test-{label}-{}.json",
            std::process::id()
        ))
    }

    #[test]
    fn config_round_trips_last_root() {
        let path = temp_path("roundtrip");
        let _ = fs::remove_file(&path);
        let config = Config {
            last_root: Some(PathBuf::from("/music/collection")),
        };
        save_config_to(&path, &config).expect("save config");
        assert_eq!(load_config_from(&path), Ok(config));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn missing_config_loads_defaults_and_invalid_config_is_reported() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);
        assert_eq!(load_config_from(&path), Ok(Config::default()));

        let bad_path = temp_path("invalid");
        fs::write(&bad_path, b"{ not json").expect("write invalid config");
        assert!(load_config_from(Path::new(&bad_path)).is_err());
        let _ = fs::remove_file(&bad_path);
    }
}
