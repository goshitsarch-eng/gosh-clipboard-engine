use crate::settings::{AppSettings, TrustedDevice};
use crate::storage::Database;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

/// Engine state container - framework-agnostic application state
pub struct EngineState {
    /// Clipboard history database
    pub database: Mutex<Database>,
    /// Application settings
    pub settings: RwLock<AppSettings>,
    /// Path to settings file
    pub settings_path: PathBuf,
    /// Directory for storing images
    pub images_dir: PathBuf,
    /// Configuration directory
    pub config_dir: PathBuf,
    /// Trusted devices list
    pub trusted_devices: RwLock<Vec<TrustedDevice>>,
}

impl EngineState {
    pub fn new(
        database: Database,
        settings: AppSettings,
        settings_path: PathBuf,
        images_dir: PathBuf,
        config_dir: PathBuf,
        trusted_devices: Vec<TrustedDevice>,
    ) -> Self {
        Self {
            database: Mutex::new(database),
            settings: RwLock::new(settings),
            settings_path,
            images_dir,
            config_dir,
            trusted_devices: RwLock::new(trusted_devices),
        }
    }
}
