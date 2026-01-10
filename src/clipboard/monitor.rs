use crate::clipboard::{image::store_arboard_image, ClipboardEntry};
use arboard::Clipboard;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, RwLock};

/// Clipboard monitor that polls for changes
pub struct ClipboardMonitor {
    /// Channel to send new clipboard entries
    change_tx: broadcast::Sender<ClipboardEntry>,
    /// Directory to store images
    images_dir: PathBuf,
    /// Maximum image size in bytes
    max_image_size: u64,
    /// Flag to stop monitoring
    running: Arc<RwLock<bool>>,
}

impl ClipboardMonitor {
    pub fn new(
        change_tx: broadcast::Sender<ClipboardEntry>,
        images_dir: PathBuf,
        max_image_size: u64,
    ) -> Self {
        Self {
            change_tx,
            images_dir,
            max_image_size,
            running: Arc::new(RwLock::new(true)),
        }
    }

    /// Stop the clipboard monitor
    pub async fn stop(&self) {
        let mut running = self.running.write().await;
        *running = false;
    }

    /// Start monitoring clipboard changes
    pub async fn start_monitoring(self) {
        let mut clipboard = match Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                log::error!("Failed to access clipboard: {}", e);
                return;
            }
        };

        let mut last_text_hash: Option<u64> = None;
        let mut last_image_hash: Option<u64> = None;

        loop {
            // Check if we should stop
            {
                let running = self.running.read().await;
                if !*running {
                    log::info!("Clipboard monitor stopping");
                    break;
                }
            }

            // Check for text changes
            if let Ok(text) = clipboard.get_text() {
                if !text.is_empty() {
                    let hash = hash_string(&text);
                    if last_text_hash != Some(hash) {
                        last_text_hash = Some(hash);
                        last_image_hash = None; // Reset image hash when text changes

                        let entry = ClipboardEntry::new_text(text);
                        if let Err(e) = self.change_tx.send(entry) {
                            log::warn!("Failed to send clipboard text change: {}", e);
                        }
                    }
                }
            }

            // Check for image changes
            if let Ok(img) = clipboard.get_image() {
                let hash = hash_image_data(&img);
                if last_image_hash != Some(hash) {
                    last_image_hash = Some(hash);
                    last_text_hash = None; // Reset text hash when image changes

                    // Store the image
                    match store_arboard_image(&img, &self.images_dir, self.max_image_size) {
                        Ok(image_data) => {
                            let entry = ClipboardEntry::new_image(image_data);
                            if let Err(e) = self.change_tx.send(entry) {
                                log::warn!("Failed to send clipboard image change: {}", e);
                            }
                        }
                        Err(e) => {
                            log::warn!("Failed to store clipboard image: {}", e);
                        }
                    }
                }
            }

            // Poll interval
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}

/// Hash a string for comparison
fn hash_string(s: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

/// Hash image data for comparison
fn hash_image_data(img: &arboard::ImageData) -> u64 {
    let mut hasher = DefaultHasher::new();
    img.bytes.hash(&mut hasher);
    img.width.hash(&mut hasher);
    img.height.hash(&mut hasher);
    hasher.finish()
}
