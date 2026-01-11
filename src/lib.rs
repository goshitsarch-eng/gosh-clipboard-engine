//! Gosh Clipboard Engine - A reusable clipboard management library
//!
//! This library provides core clipboard functionality without any GUI dependencies:
//! - Clipboard monitoring and history
//! - Image storage and thumbnails
//! - SQLite-based persistence
//! - Network clipboard transfer protocol
//! - Settings and trusted device management
//!
//! # Example
//!
//! ```rust,no_run
//! use gosh_clipboard_engine::{EngineBuilder, NoOpEmitter};
//! use std::sync::Arc;
//!
//! #[tokio::main]
//! async fn main() {
//!     // Build the engine state
//!     let engine_state = EngineBuilder::new()
//!         .build()
//!         .expect("Failed to initialize engine");
//!
//!     // Use with a no-op emitter for headless operation
//!     let emitter = Arc::new(NoOpEmitter);
//!
//!     // Start the clipboard monitor, network server, etc.
//! }
//! ```

pub mod clipboard;
pub mod error;
pub mod events;
pub mod network;
pub mod protocol;
pub mod settings;
pub mod state;
pub mod storage;

// Convenience re-exports for common types

// Protocol types (these cross the engine boundary)
pub use protocol::{
    // Clipboard data
    ClipboardContent, ClipboardEntry, ClipboardSource, ImageData,
    // Settings
    AppSettings, HotkeySettings, Theme, TrustedDevice,
    // Events
    EngineEvent,
    // Errors
    ProtocolError,
    // Network transfer
    ClipboardTransferRequest, ClipboardTransferResponse, DeviceInfoResponse, HealthResponse,
    PendingClipboard, TransferContent, TransferImageData, TransferStatus,
};

// Event emitter trait and implementations
pub use events::{EventEmitter, LoggingEmitter, NoOpEmitter};

// Internal types exposed for advanced usage
pub use clipboard::monitor::ClipboardMonitor;
pub use clipboard::ImageError;
pub use error::EngineError;
pub use network::{NetworkClient, NetworkServer, ServerState};
pub use settings::{is_trusted, load_trusted_devices, save_trusted_devices, update_last_seen, SettingsError};
pub use state::EngineState;
pub use storage::{Database, DatabaseError};

use directories::ProjectDirs;
use std::path::PathBuf;
use std::sync::Arc;

/// Builder for creating an engine instance
pub struct EngineBuilder {
    config_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    settings: Option<AppSettings>,
}

impl EngineBuilder {
    pub fn new() -> Self {
        Self {
            config_dir: None,
            data_dir: None,
            settings: None,
        }
    }

    /// Set a custom configuration directory
    pub fn config_dir(mut self, path: PathBuf) -> Self {
        self.config_dir = Some(path);
        self
    }

    /// Set a custom data directory
    pub fn data_dir(mut self, path: PathBuf) -> Self {
        self.data_dir = Some(path);
        self
    }

    /// Set custom settings (skips loading from file)
    pub fn settings(mut self, settings: AppSettings) -> Self {
        self.settings = Some(settings);
        self
    }

    /// Build the engine state
    pub fn build(self) -> Result<Arc<EngineState>, EngineError> {
        // Get project directories
        let project_dirs = ProjectDirs::from("com", "gosh", "clipboard-manager")
            .ok_or_else(|| EngineError::Config("Failed to get project directories".into()))?;

        let config_dir = self
            .config_dir
            .unwrap_or_else(|| project_dirs.config_dir().to_path_buf());
        let data_dir = self
            .data_dir
            .unwrap_or_else(|| project_dirs.data_dir().to_path_buf());
        let images_dir = data_dir.join("images");

        // Create directories
        std::fs::create_dir_all(&config_dir)?;
        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&images_dir)?;

        // Load or use provided settings
        let settings_path = config_dir.join("settings.json");
        let settings = match self.settings {
            Some(s) => s,
            None => AppSettings::load(&settings_path)?,
        };

        // Load trusted devices
        let trusted_devices = load_trusted_devices(&config_dir);

        // Open database
        let db_path = data_dir.join("clipboard.db");
        let database = Database::open(&db_path)?;

        Ok(Arc::new(EngineState::new(
            database,
            settings,
            settings_path,
            images_dir,
            config_dir,
            trusted_devices,
        )))
    }
}

impl Default for EngineBuilder {
    fn default() -> Self {
        Self::new()
    }
}
