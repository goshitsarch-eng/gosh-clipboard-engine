use crate::clipboard::ClipboardContent;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

/// Request to transfer clipboard to another device
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardTransferRequest {
    /// Unique request ID
    pub id: String,
    /// Name of the sending device
    pub sender_device_name: String,
    /// IP address of the sender
    pub sender_ip: String,
    /// The clipboard content to transfer
    pub content: TransferContent,
    /// Unix timestamp in milliseconds
    pub timestamp: i64,
}

/// Content for network transfer (includes base64 image data)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum TransferContent {
    Text(String),
    Image(TransferImageData),
}

/// Image data for network transfer (includes base64 encoded data)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferImageData {
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub mime_type: String,
    /// Base64 encoded PNG image data
    pub base64_data: String,
}

/// Response to a clipboard transfer request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardTransferResponse {
    /// Whether the transfer was accepted
    pub accepted: bool,
    /// Optional message (e.g., reason for rejection)
    pub message: Option<String>,
    /// Status of the request
    pub status: TransferStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TransferStatus {
    /// Transfer was accepted and clipboard was set
    Accepted,
    /// Transfer is pending user approval
    Pending,
    /// Transfer was rejected by user
    Rejected,
    /// Transfer failed due to an error
    Error,
}

/// Health check response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub app: String,
    pub version: String,
}

/// Device info response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfoResponse {
    pub device_name: String,
    pub app_version: String,
}

/// Pending clipboard approval for frontend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingClipboard {
    pub request: ClipboardTransferRequest,
    pub received_at: i64,
}

impl TransferContent {
    /// Convert from ClipboardContent (reading image from disk if needed)
    pub fn from_clipboard_content(
        content: &ClipboardContent,
        images_dir: &std::path::Path,
    ) -> Result<Self, String> {
        match content {
            ClipboardContent::Text(text) => Ok(TransferContent::Text(text.clone())),
            ClipboardContent::Image(img_data) => {
                let path = images_dir.join(&img_data.filename);
                let bytes =
                    std::fs::read(&path).map_err(|e| format!("Failed to read image: {}", e))?;
                let base64_data = STANDARD.encode(&bytes);

                Ok(TransferContent::Image(TransferImageData {
                    width: img_data.width,
                    height: img_data.height,
                    size_bytes: img_data.size_bytes,
                    mime_type: img_data.mime_type.clone(),
                    base64_data,
                }))
            }
        }
    }

    /// Convert to ClipboardContent (saving image to disk if needed)
    pub fn to_clipboard_content(
        &self,
        images_dir: &std::path::Path,
        max_image_size: u64,
    ) -> Result<ClipboardContent, String> {
        match self {
            TransferContent::Text(text) => Ok(ClipboardContent::Text(text.clone())),
            TransferContent::Image(img_data) => {
                let bytes = STANDARD
                    .decode(&img_data.base64_data)
                    .map_err(|e| format!("Failed to decode base64: {}", e))?;

                let stored =
                    crate::clipboard::image::store_image(&bytes, images_dir, max_image_size)
                        .map_err(|e| format!("Failed to store image: {}", e))?;

                Ok(ClipboardContent::Image(stored))
            }
        }
    }
}
