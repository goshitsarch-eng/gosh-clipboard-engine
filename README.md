# Gosh Clipboard Engine

A framework-agnostic Rust library for building clipboard managers. Provides clipboard monitoring, history storage, image handling, and network clipboard sharing without any GUI dependencies.

## Features

- **Clipboard Monitoring** - Polls system clipboard for text and image changes
- **History Storage** - SQLite-based persistence with search, pagination, and pinning
- **Image Handling** - Automatic thumbnail generation and storage management
- **Network Sharing** - HTTP-based protocol for sending/receiving clipboard between devices
- **Trusted Devices** - Manage which devices can auto-send clipboard content
- **Framework Agnostic** - No GUI dependencies; use with Tauri, egui, CLI, or any Rust application

## Installation

Add to your `Cargo.toml`:

```toml
[dependencies]
gosh-clipboard-engine = { git = "https://github.com/yourusername/gosh-clipboard-engine" }
```

Or for local development:

```toml
[dependencies]
gosh-clipboard-engine = { path = "../gosh-clipboard-engine" }
```

## Quick Start

```rust
use gosh_clipboard_engine::{
    EngineBuilder, EngineState, ClipboardMonitor, NetworkServer,
    EventEmitter, EngineEvent, NoOpEmitter,
};
use std::sync::Arc;
use tokio::sync::broadcast;

#[tokio::main]
async fn main() {
    // 1. Build the engine state
    let engine = EngineBuilder::new()
        .build()
        .expect("Failed to initialize engine");

    // 2. Create an event emitter (use NoOpEmitter for headless operation)
    let emitter = Arc::new(NoOpEmitter);

    // 3. Set up clipboard monitoring
    let (tx, mut rx) = broadcast::channel(100);
    let settings = engine.settings.read().unwrap();

    let monitor = ClipboardMonitor::new(
        tx,
        engine.images_dir.clone(),
        settings.max_image_size_bytes(),
    );

    // 4. Spawn the monitor
    tokio::spawn(async move {
        monitor.start_monitoring().await;
    });

    // 5. Handle clipboard changes
    let engine_clone = engine.clone();
    tokio::spawn(async move {
        while let Ok(entry) = rx.recv().await {
            let db = engine_clone.database.lock().unwrap();
            db.insert_entry(&entry).unwrap();
            println!("New clipboard entry: {}", entry.id);
        }
    });

    // 6. Optionally start the network server
    let server = NetworkServer::new(53318, engine.clone(), emitter);
    server.start().await.unwrap();
}
```

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        Your Application                          │
│  (Tauri, egui, CLI, etc.)                                       │
├─────────────────────────────────────────────────────────────────┤
│                         Protocol Layer                           │
│  Types that cross the engine boundary:                          │
│  - Data: ClipboardEntry, AppSettings, TrustedDevice             │
│  - Events: EngineEvent                                          │
│  - Errors: ProtocolError                                        │
│  - Network: ClipboardTransferRequest, TransferContent, etc.     │
├─────────────────────────────────────────────────────────────────┤
│                     EventEmitter Trait                           │
│  (Implement this to receive EngineEvent from the engine)        │
├─────────────────────────────────────────────────────────────────┤
│                    Engine Internals                              │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐              │
│  │  Clipboard  │  │   Storage   │  │   Network   │              │
│  │  - Monitor  │  │  - Database │  │  - Server   │              │
│  │  - Image    │  │  - SQLite   │  │  - Client   │              │
│  └─────────────┘  └─────────────┘  └─────────────┘              │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐              │
│  │  Settings   │  │EngineState  │  │   Errors    │              │
│  │  - Config   │  │  - Central  │  │EngineError  │              │
│  │  - Devices  │  │    State    │  │DatabaseError│              │
│  └─────────────┘  └─────────────┘  └─────────────┘              │
└─────────────────────────────────────────────────────────────────┘
```

**Golden rule**: If it crosses the engine boundary → `protocol`. If it's internal → engine.

## Core Concepts

### EngineState

The central state container that holds all shared resources:

```rust
pub struct EngineState {
    pub database: Mutex<Database>,           // Clipboard history database
    pub settings: RwLock<AppSettings>,       // Application settings
    pub settings_path: PathBuf,              // Path to settings file
    pub images_dir: PathBuf,                 // Directory for image storage
    pub config_dir: PathBuf,                 // Configuration directory
    pub trusted_devices: RwLock<Vec<TrustedDevice>>,  // Trusted devices list
}
```

Create it using `EngineBuilder`:

```rust
// With defaults (uses system directories)
let engine = EngineBuilder::new().build()?;

// With custom directories
let engine = EngineBuilder::new()
    .config_dir("/path/to/config".into())
    .data_dir("/path/to/data".into())
    .build()?;

// With custom settings
let engine = EngineBuilder::new()
    .settings(AppSettings {
        device_name: "My Device".to_string(),
        server_port: 8080,
        max_history_size: 1000,
        ..Default::default()
    })
    .build()?;
```

### EventEmitter Trait

The engine emits events through this trait. Implement it to integrate with your application's event system.

`EngineEvent` is defined in the `protocol` module (it crosses the engine boundary):

```rust
// From protocol module
pub enum EngineEvent {
    ClipboardChanged(ClipboardEntry),      // New local clipboard entry
    ClipboardReceived(ClipboardEntry),     // Received from network
    ClipboardApprovalNeeded(PendingClipboard), // Pending user approval
}

// From events module
pub trait EventEmitter: Send + Sync + 'static {
    fn emit(&self, event: EngineEvent) -> Result<(), String>;
}
```

**Built-in implementations:**

```rust
// Silent (discards all events)
let emitter = NoOpEmitter;

// Logging (logs events at debug level)
let emitter = LoggingEmitter;
```

**Custom implementation example (for Tauri):**

```rust
use gosh_clipboard_engine::{EngineEvent, EventEmitter};
use tauri::{AppHandle, Emitter};

pub struct TauriEventBridge {
    app_handle: AppHandle,
}

impl EventEmitter for TauriEventBridge {
    fn emit(&self, event: EngineEvent) -> Result<(), String> {
        match event {
            EngineEvent::ClipboardChanged(entry) => {
                self.app_handle.emit("clipboard-changed", &entry)
                    .map_err(|e| e.to_string())
            }
            EngineEvent::ClipboardReceived(entry) => {
                self.app_handle.emit("clipboard-received", &entry)
                    .map_err(|e| e.to_string())
            }
            EngineEvent::ClipboardApprovalNeeded(pending) => {
                self.app_handle.emit("clipboard-approval-needed", &pending)
                    .map_err(|e| e.to_string())
            }
        }
    }
}
```

## Modules

### Protocol

The `protocol` module defines all types that cross the engine boundary. This is the contract between the engine and consumers.

```rust
use gosh_clipboard_engine::{
    // Data types
    ClipboardEntry, ClipboardContent, ClipboardSource, ImageData,
    AppSettings, HotkeySettings, Theme, TrustedDevice,

    // Events (emitted to consumers)
    EngineEvent,

    // Errors (returned to consumers)
    ProtocolError,

    // Network transfer types
    ClipboardTransferRequest, ClipboardTransferResponse,
    TransferContent, TransferImageData, TransferStatus,
    PendingClipboard,
};
```

**What belongs in protocol:**
- Data returned from queries (`ClipboardEntry`, `AppSettings`)
- Events emitted to the application (`EngineEvent`)
- Errors returned at the API boundary (`ProtocolError`)
- Network message types (`ClipboardTransferRequest`, etc.)

**What stays internal:**
- Implementation details (`Database`, `EngineState`)
- Internal errors (`DatabaseError`, `SettingsError`)
- Builder patterns (`EngineBuilder`)

### Clipboard Types

Core data structures for clipboard content:

```rust
use gosh_clipboard_engine::{
    ClipboardEntry,    // A single history entry
    ClipboardContent,  // Text or Image enum
    ClipboardSource,   // Local or Remote
    ImageData,         // Image metadata
};

// Create entries programmatically
let text_entry = ClipboardEntry::new_text("Hello, world!".to_string());
let image_entry = ClipboardEntry::new_image(ImageData {
    filename: "abc123.png".to_string(),
    width: 800,
    height: 600,
    size_bytes: 12345,
    mime_type: "image/png".to_string(),
});

// Check content type
match &entry.content {
    ClipboardContent::Text(text) => println!("Text: {}", text),
    ClipboardContent::Image(img) => println!("Image: {}x{}", img.width, img.height),
}

// Check source
match &entry.source {
    ClipboardSource::Local => println!("Copied locally"),
    ClipboardSource::Remote { device_name, ip } => {
        println!("From {} ({})", device_name, ip);
    }
}
```

### Clipboard Monitor

Polls the system clipboard for changes:

```rust
use gosh_clipboard_engine::ClipboardMonitor;
use tokio::sync::broadcast;

let (tx, mut rx) = broadcast::channel(100);

let monitor = ClipboardMonitor::new(
    tx,
    PathBuf::from("/path/to/images"),
    10 * 1024 * 1024,  // Max image size: 10MB
);

// Start monitoring (runs until stopped)
tokio::spawn(async move {
    monitor.start_monitoring().await;
});

// Receive clipboard changes
while let Ok(entry) = rx.recv().await {
    println!("Clipboard changed: {:?}", entry.content);
}

// Stop monitoring
monitor.stop().await;
```

The monitor:
- Polls every 500ms
- Detects both text and image changes
- Uses hashing to avoid duplicate entries
- Automatically stores images to disk
- Generates thumbnails for images

### Database

SQLite-based storage for clipboard history:

```rust
use gosh_clipboard_engine::Database;

let db = Database::open(Path::new("/path/to/clipboard.db"))?;

// Insert entry
db.insert_entry(&entry)?;

// Get history (paginated, sorted by pinned then date)
let entries = db.get_history(50, 0)?;  // limit, offset

// Get single entry
let entry = db.get_entry("uuid-here")?;

// Search by text content
let results = db.search("search term")?;

// Pin/unpin entries
db.set_pinned("uuid-here", true)?;

// Delete entry
let deleted = db.delete_entry("uuid-here")?;

// Clear history (optionally keep pinned)
let deleted_images = db.clear_history(true)?;  // keep_pinned = true

// Enforce history limit (deletes oldest unpinned entries)
let deleted_images = db.enforce_limit(500)?;

// Get total count
let count = db.count()?;
```

### Image Handling

Store and manage clipboard images:

```rust
use gosh_clipboard_engine::clipboard::image::{
    store_image,
    store_arboard_image,
    delete_image,
    thumbnail_filename,
    arboard_to_dynamic_image,
};

// Store image from bytes
let image_data = store_image(
    &raw_bytes,
    Path::new("/path/to/images"),
    10 * 1024 * 1024,  // max size
)?;

// Store from arboard ImageData (from clipboard)
let image_data = store_arboard_image(
    &arboard_image,
    Path::new("/path/to/images"),
    10 * 1024 * 1024,
)?;

// Delete image and its thumbnail
delete_image("abc123.png", Path::new("/path/to/images"))?;

// Get thumbnail filename
let thumb = thumbnail_filename("abc123.png");  // "abc123_thumb.png"
```

Images are stored as PNG files with auto-generated UUIDs. Thumbnails (150x150 max) are created automatically.

### Settings

Application configuration:

```rust
use gosh_clipboard_engine::{AppSettings, Theme, HotkeySettings};

// Load from file (or create defaults)
let settings = AppSettings::load(Path::new("settings.json"))?;

// Access settings
println!("Device: {}", settings.device_name);
println!("Port: {}", settings.server_port);
println!("Max history: {}", settings.max_history_size);
println!("Max image MB: {}", settings.max_image_size_mb);

// Get max image size in bytes
let max_bytes = settings.max_image_size_bytes();

// Save settings
settings.save(Path::new("settings.json"))?;

// Default settings
let defaults = AppSettings::default();
// device_name: system hostname
// server_port: 53318
// max_history_size: 500
// max_image_size_mb: 10
// theme: Theme::Dark
// hotkeys: default hotkey settings
```

### Trusted Devices

Manage devices that can auto-send clipboard:

```rust
use gosh_clipboard_engine::{
    TrustedDevice,
    load_trusted_devices,
    save_trusted_devices,
    is_trusted,
    update_last_seen,
};

// Load from config directory
let devices = load_trusted_devices(Path::new("/path/to/config"));

// Check if IP is trusted
if is_trusted(&devices, "192.168.1.100") {
    println!("Device is trusted");
}

// Update last seen timestamp
let mut devices = devices;
update_last_seen(&mut devices, "192.168.1.100");

// Add new trusted device
devices.push(TrustedDevice {
    ip: "192.168.1.101".to_string(),
    device_name: "My Phone".to_string(),
    added_at: chrono::Utc::now().timestamp_millis(),
    last_seen: None,
});

// Save to disk
save_trusted_devices(Path::new("/path/to/config"), &devices)?;
```

### Network Server

HTTP server for receiving clipboard from other devices:

```rust
use gosh_clipboard_engine::{NetworkServer, EngineState, EventEmitter};
use std::sync::Arc;

let engine: Arc<EngineState> = /* ... */;
let emitter: Arc<dyn EventEmitter> = /* ... */;

let server = NetworkServer::new(
    53318,           // port
    engine.clone(),
    emitter,
);

// Start server (blocks until error)
server.start().await?;
```

**Endpoints:**

| Method | Path | Description |
|--------|------|-------------|
| POST | `/clipboard` | Receive clipboard from another device |
| POST | `/clipboard/approve` | Approve pending transfer |
| POST | `/clipboard/reject` | Reject pending transfer |
| GET | `/health` | Health check |
| GET | `/info` | Device information |

### Network Client

Send clipboard to other devices:

```rust
use gosh_clipboard_engine::{
    NetworkClient,
    ClipboardTransferRequest,
    TransferContent,
};

let client = NetworkClient::new();

// Check if peer is reachable
let reachable = client.check_peer("192.168.1.100", 53318).await?;

// Get peer info
let info = client.get_peer_info("192.168.1.100", 53318).await?;
println!("Peer: {} (v{})", info.device_name, info.app_version);

// Send clipboard
let request = ClipboardTransferRequest {
    id: uuid::Uuid::new_v4().to_string(),
    sender_device_name: "My PC".to_string(),
    sender_ip: "192.168.1.50".to_string(),
    content: TransferContent::Text("Hello from PC!".to_string()),
    timestamp: chrono::Utc::now().timestamp_millis(),
};

let response = client.send_clipboard("192.168.1.100", 53318, request).await?;

match response.status {
    TransferStatus::Accepted => println!("Accepted!"),
    TransferStatus::Pending => println!("Awaiting approval..."),
    TransferStatus::Rejected => println!("Rejected"),
    TransferStatus::Error => println!("Error: {:?}", response.message),
}
```

### Network Protocol

Data structures for network transfer:

```rust
use gosh_clipboard_engine::{
    ClipboardTransferRequest,
    ClipboardTransferResponse,
    TransferContent,
    TransferImageData,
    TransferStatus,
    PendingClipboard,
};

// Convert clipboard content for transfer
let transfer_content = TransferContent::from_clipboard_content(
    &entry.content,
    Path::new("/path/to/images"),
)?;

// Convert received content back to clipboard content
let clipboard_content = transfer_content.to_clipboard_content(
    Path::new("/path/to/images"),
    10 * 1024 * 1024,  // max image size
)?;
```

## Complete Example: CLI Clipboard Manager

```rust
use gosh_clipboard_engine::{
    EngineBuilder, ClipboardMonitor, ClipboardContent,
    NoOpEmitter, NetworkServer,
};
use std::sync::Arc;
use tokio::sync::broadcast;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();

    // Initialize engine
    let engine = EngineBuilder::new().build()?;
    let settings = engine.settings.read().unwrap().clone();

    println!("Clipboard Manager started");
    println!("Device: {}", settings.device_name);
    println!("Port: {}", settings.server_port);

    // Set up clipboard monitoring
    let (tx, mut rx) = broadcast::channel(100);
    let monitor = ClipboardMonitor::new(
        tx,
        engine.images_dir.clone(),
        settings.max_image_size_bytes(),
    );

    // Spawn monitor
    tokio::spawn(async move {
        monitor.start_monitoring().await;
    });

    // Handle clipboard changes
    let engine_for_changes = engine.clone();
    let max_history = settings.max_history_size;
    tokio::spawn(async move {
        while let Ok(entry) = rx.recv().await {
            // Print to console
            match &entry.content {
                ClipboardContent::Text(text) => {
                    let preview = if text.len() > 50 {
                        format!("{}...", &text[..50])
                    } else {
                        text.clone()
                    };
                    println!("[CLIPBOARD] Text: {}", preview);
                }
                ClipboardContent::Image(img) => {
                    println!("[CLIPBOARD] Image: {}x{}", img.width, img.height);
                }
            }

            // Save to database
            if let Ok(db) = engine_for_changes.database.lock() {
                let _ = db.insert_entry(&entry);
                let _ = db.enforce_limit(max_history);
            }
        }
    });

    // Start network server
    let emitter = Arc::new(NoOpEmitter);
    let server = NetworkServer::new(settings.server_port, engine, emitter);

    println!("Network server listening on port {}", settings.server_port);
    server.start().await?;

    Ok(())
}
```

## Error Handling

The engine has two error layers:

### ProtocolError (boundary errors)

Errors returned to consumers at the API boundary. These are serializable and suitable for display:

```rust
use gosh_clipboard_engine::ProtocolError;

// Handle errors from engine operations
match result {
    Err(ProtocolError::NotFound { resource, id }) => {
        println!("{} not found: {}", resource, id);
    }
    Err(ProtocolError::InvalidInput { message }) => {
        println!("Bad input: {}", message);
    }
    Err(ProtocolError::Storage { message }) => {
        println!("Storage failed: {}", message);
    }
    Err(ProtocolError::Network { message }) => {
        println!("Network error: {}", message);
    }
    Err(ProtocolError::Config { message }) => {
        println!("Config error: {}", message);
    }
    Err(ProtocolError::Clipboard { message }) => {
        println!("Clipboard error: {}", message);
    }
    Ok(value) => { /* success */ }
}
```

Internal errors are automatically converted to `ProtocolError` at the boundary:

```rust
// Internal DatabaseError::NotFound becomes ProtocolError::NotFound
// Internal SettingsError becomes ProtocolError::Config
// etc.
```

### Internal Errors (engine internals)

For advanced usage, internal error types are also exported:

```rust
use gosh_clipboard_engine::{
    EngineError,      // Unified internal error
    DatabaseError,    // Database operations
    SettingsError,    // Settings I/O
    ImageError,       // Image processing
};

// EngineError variants
match error {
    EngineError::Database(e) => { /* DatabaseError */ }
    EngineError::Settings(e) => { /* SettingsError */ }
    EngineError::Image(e) => { /* ImageError */ }
    EngineError::Io(e) => { /* std::io::Error */ }
    EngineError::Config(msg) => { /* Configuration error */ }
    EngineError::Network(msg) => { /* Network error */ }
    EngineError::Clipboard(msg) => { /* Clipboard access error */ }
}

// Convert internal to protocol error
let protocol_err: ProtocolError = engine_err.into();
```

## Directory Structure

The engine uses the following default directories (via `directories` crate):

| Platform | Config | Data |
|----------|--------|------|
| Linux | `~/.config/clipboard-manager` | `~/.local/share/clipboard-manager` |
| macOS | `~/Library/Application Support/com.gosh.clipboard-manager` | Same |
| Windows | `C:\Users\<User>\AppData\Roaming\gosh\clipboard-manager` | Same |

**Files created:**
- `config/settings.json` - Application settings
- `config/trusted_devices.json` - Trusted devices list
- `data/clipboard.db` - SQLite database
- `data/images/` - Stored clipboard images

## Thread Safety

- `EngineState` is wrapped in `Arc` for sharing across threads
- `Database` is protected by `Mutex`
- `AppSettings` and `TrustedDevices` use `RwLock`
- All public types are `Send + Sync`

## Dependencies

| Crate | Purpose |
|-------|---------|
| `tokio` | Async runtime |
| `arboard` | System clipboard access |
| `rusqlite` | SQLite database |
| `image` | Image processing |
| `axum` | HTTP server |
| `reqwest` | HTTP client |
| `serde` | Serialization |
| `chrono` | Timestamps |
| `uuid` | Unique IDs |
| `thiserror` | Error handling |
| `directories` | System directories |

## License

MIT
