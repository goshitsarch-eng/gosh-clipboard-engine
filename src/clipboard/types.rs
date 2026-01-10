use serde::{Deserialize, Serialize};

/// Clipboard content can be either text or an image
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum ClipboardContent {
    Text(String),
    Image(ImageData),
}

/// Image metadata stored in the database, actual file stored on disk
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageData {
    /// Unique filename in images directory (e.g., "abc123.png")
    pub filename: String,
    /// Image width in pixels
    pub width: u32,
    /// Image height in pixels
    pub height: u32,
    /// File size in bytes
    pub size_bytes: u64,
    /// MIME type (image/png)
    pub mime_type: String,
}

/// A single clipboard history entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    /// Unique identifier (UUID)
    pub id: String,
    /// The clipboard content
    pub content: ClipboardContent,
    /// Unix timestamp in milliseconds
    pub created_at: i64,
    /// Where this entry came from
    pub source: ClipboardSource,
    /// Whether this entry is pinned
    pub pinned: bool,
    /// Preview text (first 100 chars for text, None for images)
    pub preview_text: Option<String>,
}

/// Source of a clipboard entry
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ClipboardSource {
    /// Copied locally on this device
    Local,
    /// Received from another device
    Remote { device_name: String, ip: String },
}

impl ClipboardEntry {
    /// Create a new text clipboard entry
    pub fn new_text(text: String) -> Self {
        let preview = if text.len() > 100 {
            Some(text.chars().take(100).collect())
        } else {
            Some(text.clone())
        };

        Self {
            id: uuid::Uuid::new_v4().to_string(),
            content: ClipboardContent::Text(text),
            created_at: chrono::Utc::now().timestamp_millis(),
            source: ClipboardSource::Local,
            pinned: false,
            preview_text: preview,
        }
    }

    /// Create a new image clipboard entry
    pub fn new_image(image_data: ImageData) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            content: ClipboardContent::Image(image_data),
            created_at: chrono::Utc::now().timestamp_millis(),
            source: ClipboardSource::Local,
            pinned: false,
            preview_text: None,
        }
    }
}
