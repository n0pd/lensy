use std::fs;
use std::io::BufReader;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AppConfig {
    pub version: String,
    pub paths: PathsConfig,
    pub osc: OscConfig,
    pub thumbnail: ThumbnailConfig,
    pub ui: UiConfig,
    pub monitoring: MonitoringConfig,
    pub performance: PerformanceConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: "1.0.0".to_string(),
            paths: PathsConfig::default(),
            osc: OscConfig::default(),
            thumbnail: ThumbnailConfig::default(),
            ui: UiConfig::default(),
            monitoring: MonitoringConfig::default(),
            performance: PerformanceConfig::default(),
        }
    }
}

impl AppConfig {
    pub fn load_or_default() -> Result<Self> {
        let path = config_path();
        if !path.exists() {
            return Ok(Self::default());
        }

        let file = fs::File::open(&path)
            .with_context(|| format!("failed to open config file at {}", path.display()))?;
        let reader = BufReader::new(file);
        let config = serde_json::from_reader(reader)
            .with_context(|| format!("failed to parse config file at {}", path.display()))?;
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        let path = config_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| {
                format!("failed to create config directory at {}", dir.display())
            })?;
        }

        let json =
            serde_json::to_string_pretty(self).context("failed to serialize config to JSON")?;
        fs::write(&path, json)
            .with_context(|| format!("failed to write config file to {}", path.display()))?;
        Ok(())
    }

    pub fn reset_to_default() -> Result<Self> {
        let config = Self::default();
        config.save()?;
        Ok(config)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PathsConfig {
    pub vrchat_photos: String,
    pub vrchat_log: String,
    pub database: String,
}

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            vrchat_photos: "%USERPROFILE%/Pictures/VRChat".to_string(),
            vrchat_log: "%LOCALAPPDATA%Low/VRChat/VRChat".to_string(),
            database: "%LOCALAPPDATA%/lensy/photos.db".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OscConfig {
    pub enabled: bool,
    pub port: u16,
    pub address: String,
}

impl Default for OscConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 9001,
            address: "127.0.0.1".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ThumbnailConfig {
    pub size: (u32, u32),
    pub quality: u8,
    pub format: String,
    pub cache_enabled: bool,
}

impl Default for ThumbnailConfig {
    fn default() -> Self {
        Self {
            size: (400, 400),
            quality: 85,
            format: "jpeg".to_string(),
            cache_enabled: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UiConfig {
    pub theme: String,
    pub grid_columns: String,
    pub thumbnail_size: String,
    pub show_metadata_overlay: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: "auto".to_string(),
            grid_columns: "auto".to_string(),
            thumbnail_size: "medium".to_string(),
            show_metadata_overlay: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MonitoringConfig {
    pub auto_start: bool,
    pub scan_on_startup: bool,
    pub initial_scan_completed: bool,
    pub watch_log_file: bool,
}

impl Default for MonitoringConfig {
    fn default() -> Self {
        Self {
            auto_start: true,
            scan_on_startup: true,
            initial_scan_completed: false,
            watch_log_file: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PerformanceConfig {
    pub max_thumbnail_cache_mb: u32,
    pub concurrent_thumbnail_generation: u32,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            max_thumbnail_cache_mb: 500,
            concurrent_thumbnail_generation: 4,
        }
    }
}

fn config_path() -> PathBuf {
    config_directory().join(CONFIG_FILE_NAME)
}

fn config_directory() -> PathBuf {
    let base = config_base_dir();
    base.join("lensy")
}

fn config_base_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn default_config_serializes_and_persists() {
        let dir = tempdir().unwrap();
        let original = std::env::var_os("LOCALAPPDATA");
        std::env::set_var("LOCALAPPDATA", dir.path());

        let config = AppConfig::default();
        config.save().expect("should save config");

        let loaded = AppConfig::load_or_default().expect("should load config");
        assert_eq!(config, loaded);

        match original {
            Some(value) => std::env::set_var("LOCALAPPDATA", value),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
    }

    #[test]
    fn load_returns_default_when_missing() {
        let dir = tempdir().unwrap();
        let original = std::env::var_os("LOCALAPPDATA");
        std::env::set_var("LOCALAPPDATA", dir.path());

        let loaded = AppConfig::load_or_default().expect("should load");
        assert_eq!(loaded, AppConfig::default());

        match original {
            Some(value) => std::env::set_var("LOCALAPPDATA", value),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
    }
}
