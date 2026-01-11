//! Protocol types for the clipboard engine.
//!
//! This module defines all types that cross the engine boundary:
//! - Data types returned from queries
//! - Events emitted to consumers
//! - Errors reported to consumers
//! - Network transfer types
//!
//! **Golden rule**: If it crosses the engine boundary → protocol.
//! If it's internal → engine.

use serde::{Deserialize, Serialize};

// =============================================================================
// Re-exports: Data types that cross the boundary
// =============================================================================

// Clipboard data types
pub use crate::clipboard::{ClipboardContent, ClipboardEntry, ClipboardSource, ImageData};

// Settings types
pub use crate::settings::{AppSettings, HotkeySettings, Theme, TrustedDevice};

// Network transfer types (HTTP API contract)
pub use crate::network::protocol::{
    ClipboardTransferRequest, ClipboardTransferResponse, DeviceInfoResponse, HealthResponse,
    PendingClipboard, TransferContent, TransferImageData, TransferStatus,
};

// =============================================================================
// Events: Emitted from engine to consumers
// =============================================================================

/// Events emitted by the engine to notify consumers of state changes.
///
/// Consumers implement [`crate::events::EventEmitter`] to receive these events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineEvent {
    /// A new clipboard entry was captured locally.
    ClipboardChanged(ClipboardEntry),

    /// A clipboard entry was received from a remote device and applied.
    ClipboardReceived(ClipboardEntry),

    /// A clipboard transfer from an untrusted device requires user approval.
    ClipboardApprovalNeeded(PendingClipboard),
}

// =============================================================================
// Errors: Reported to consumers at the boundary
// =============================================================================

/// Errors returned to consumers at the engine boundary.
///
/// These are user-facing errors suitable for display or logging.
/// Internal errors (DatabaseError, etc.) are mapped to these at the boundary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProtocolError {
    /// Requested resource was not found.
    NotFound {
        resource: String,
        id: String,
    },

    /// Input validation failed.
    InvalidInput {
        message: String,
    },

    /// Storage operation failed.
    Storage {
        message: String,
    },

    /// Network operation failed.
    Network {
        message: String,
    },

    /// Configuration error.
    Config {
        message: String,
    },

    /// Clipboard access failed.
    Clipboard {
        message: String,
    },
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound { resource, id } => write!(f, "{} not found: {}", resource, id),
            Self::InvalidInput { message } => write!(f, "Invalid input: {}", message),
            Self::Storage { message } => write!(f, "Storage error: {}", message),
            Self::Network { message } => write!(f, "Network error: {}", message),
            Self::Config { message } => write!(f, "Configuration error: {}", message),
            Self::Clipboard { message } => write!(f, "Clipboard error: {}", message),
        }
    }
}

impl std::error::Error for ProtocolError {}

// Conversions from internal errors to protocol errors

impl From<crate::storage::DatabaseError> for ProtocolError {
    fn from(err: crate::storage::DatabaseError) -> Self {
        match err {
            crate::storage::DatabaseError::NotFound(id) => Self::NotFound {
                resource: "entry".to_string(),
                id,
            },
            other => Self::Storage {
                message: other.to_string(),
            },
        }
    }
}

impl From<crate::settings::SettingsError> for ProtocolError {
    fn from(err: crate::settings::SettingsError) -> Self {
        Self::Config {
            message: err.to_string(),
        }
    }
}

impl From<crate::clipboard::ImageError> for ProtocolError {
    fn from(err: crate::clipboard::ImageError) -> Self {
        Self::Storage {
            message: err.to_string(),
        }
    }
}

impl From<crate::error::EngineError> for ProtocolError {
    fn from(err: crate::error::EngineError) -> Self {
        match err {
            crate::error::EngineError::Database(e) => e.into(),
            crate::error::EngineError::Settings(e) => e.into(),
            crate::error::EngineError::Image(e) => e.into(),
            crate::error::EngineError::Io(e) => Self::Storage {
                message: e.to_string(),
            },
            crate::error::EngineError::Config(msg) => Self::Config { message: msg },
            crate::error::EngineError::Network(msg) => Self::Network { message: msg },
            crate::error::EngineError::Clipboard(msg) => Self::Clipboard { message: msg },
        }
    }
}
