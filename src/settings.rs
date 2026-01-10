use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SettingsError {
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),
}

/// Application settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    /// Device name shown to other devices
    pub device_name: String,
    /// Server port for receiving clipboard
    pub server_port: u16,
    /// Maximum number of history entries
    pub max_history_size: usize,
    /// Maximum image size in MB
    pub max_image_size_mb: u32,
    /// Theme preference
    pub theme: Theme,
    /// Global hotkey settings
    pub hotkeys: HotkeySettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeySettings {
    /// Toggle window visibility
    pub toggle_window: String,
    /// Paste previous clipboard item
    pub paste_previous: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            device_name: whoami::devicename(),
            server_port: 53318,
            max_history_size: 500,
            max_image_size_mb: 10,
            theme: Theme::Dark,
            hotkeys: HotkeySettings::default(),
        }
    }
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            toggle_window: "CommandOrControl+Shift+V".to_string(),
            paste_previous: "CommandOrControl+Shift+Z".to_string(),
        }
    }
}

impl AppSettings {
    /// Load settings from file or create defaults
    pub fn load(path: &Path) -> Result<Self, SettingsError> {
        if path.exists() {
            let contents = std::fs::read_to_string(path)?;
            let settings: Self = serde_json::from_str(&contents)?;
            Ok(settings)
        } else {
            let settings = Self::default();
            settings.save(path)?;
            Ok(settings)
        }
    }

    /// Save settings to file
    pub fn save(&self, path: &Path) -> Result<(), SettingsError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let contents = serde_json::to_string_pretty(self)?;
        std::fs::write(path, contents)?;
        Ok(())
    }

    /// Get max image size in bytes
    pub fn max_image_size_bytes(&self) -> u64 {
        self.max_image_size_mb as u64 * 1024 * 1024
    }
}

/// Trusted device for auto-accepting clipboard
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustedDevice {
    pub ip: String,
    pub device_name: String,
    pub added_at: i64,
    pub last_seen: Option<i64>,
}

/// Load trusted devices from a config directory
pub fn load_trusted_devices(config_dir: &Path) -> Vec<TrustedDevice> {
    let path = config_dir.join("trusted_devices.json");
    if path.exists() {
        if let Ok(contents) = std::fs::read_to_string(&path) {
            if let Ok(devices) = serde_json::from_str(&contents) {
                return devices;
            }
        }
    }
    Vec::new()
}

/// Save trusted devices to a config directory
pub fn save_trusted_devices(
    config_dir: &Path,
    devices: &[TrustedDevice],
) -> Result<(), SettingsError> {
    let path = config_dir.join("trusted_devices.json");
    let contents = serde_json::to_string_pretty(devices)?;
    std::fs::write(&path, contents)?;
    Ok(())
}

/// Check if an IP is in the trusted devices list
pub fn is_trusted(trusted_devices: &[TrustedDevice], ip: &str) -> bool {
    trusted_devices.iter().any(|d| d.ip == ip)
}

/// Update last seen timestamp for a trusted device
pub fn update_last_seen(trusted_devices: &mut [TrustedDevice], ip: &str) {
    if let Some(device) = trusted_devices.iter_mut().find(|d| d.ip == ip) {
        device.last_seen = Some(chrono::Utc::now().timestamp_millis());
    }
}
