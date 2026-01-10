//! Event system for the clipboard engine.
//!
//! This module provides a trait-based abstraction for emitting events
//! from the engine to the application layer, allowing the engine to
//! remain framework-agnostic.

use crate::clipboard::ClipboardEntry;
use crate::network::protocol::PendingClipboard;

/// Events that the engine can emit to the application layer.
#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// A new clipboard entry was captured locally.
    ClipboardChanged(ClipboardEntry),
    /// Remote clipboard was received and applied.
    ClipboardReceived(ClipboardEntry),
    /// Remote clipboard is pending user approval.
    ClipboardApprovalNeeded(PendingClipboard),
}

/// Trait for emitting events from the engine to the application layer.
///
/// Implement this trait to receive events from the engine. For example,
/// a Tauri application would implement this to emit events to the frontend.
pub trait EventEmitter: Send + Sync + 'static {
    /// Emit an event to the application layer.
    fn emit(&self, event: EngineEvent) -> Result<(), String>;
}

/// No-op event emitter for headless or testing use.
///
/// This emitter silently discards all events.
pub struct NoOpEmitter;

impl EventEmitter for NoOpEmitter {
    fn emit(&self, _event: EngineEvent) -> Result<(), String> {
        Ok(())
    }
}

/// Logging event emitter for debugging.
///
/// This emitter logs all events at the debug level.
pub struct LoggingEmitter;

impl EventEmitter for LoggingEmitter {
    fn emit(&self, event: EngineEvent) -> Result<(), String> {
        match &event {
            EngineEvent::ClipboardChanged(entry) => {
                log::debug!("Event: ClipboardChanged - id: {}", entry.id);
            }
            EngineEvent::ClipboardReceived(entry) => {
                log::debug!("Event: ClipboardReceived - id: {}", entry.id);
            }
            EngineEvent::ClipboardApprovalNeeded(pending) => {
                log::debug!(
                    "Event: ClipboardApprovalNeeded - from: {}",
                    pending.request.sender_device_name
                );
            }
        }
        Ok(())
    }
}
