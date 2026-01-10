use crate::clipboard::ImageData;
use image::{DynamicImage, ImageFormat};
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ImageError {
    #[error("Image too large: {0} bytes (max: {1} bytes)")]
    TooLarge(u64, u64),
    #[error("Failed to decode image: {0}")]
    DecodeError(String),
    #[error("Failed to save image: {0}")]
    SaveError(String),
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
}

/// Maximum image size in bytes (default 10MB)
pub const MAX_IMAGE_SIZE: u64 = 10 * 1024 * 1024;

/// Thumbnail size (max dimension)
pub const THUMBNAIL_SIZE: u32 = 150;

/// Store an image from raw bytes, generating a thumbnail
pub fn store_image(raw_bytes: &[u8], images_dir: &Path, max_size: u64) -> Result<ImageData, ImageError> {
    // Check size limit
    if raw_bytes.len() as u64 > max_size {
        return Err(ImageError::TooLarge(raw_bytes.len() as u64, max_size));
    }

    // Decode the image
    let img =
        image::load_from_memory(raw_bytes).map_err(|e| ImageError::DecodeError(e.to_string()))?;

    let uuid = uuid::Uuid::new_v4().to_string();
    let filename = format!("{}.png", uuid);
    let thumb_filename = format!("{}_thumb.png", uuid);

    // Create images directory if needed
    std::fs::create_dir_all(images_dir)?;

    // Save original as PNG
    let original_path = images_dir.join(&filename);
    img.save_with_format(&original_path, ImageFormat::Png)
        .map_err(|e| ImageError::SaveError(e.to_string()))?;

    // Generate and save thumbnail
    let thumb = img.thumbnail(THUMBNAIL_SIZE, THUMBNAIL_SIZE);
    let thumb_path = images_dir.join(&thumb_filename);
    thumb
        .save_with_format(&thumb_path, ImageFormat::Png)
        .map_err(|e| ImageError::SaveError(e.to_string()))?;

    // Get actual file size
    let file_size = std::fs::metadata(&original_path)?.len();

    Ok(ImageData {
        filename,
        width: img.width(),
        height: img.height(),
        size_bytes: file_size,
        mime_type: "image/png".to_string(),
    })
}

/// Delete an image and its thumbnail from disk
pub fn delete_image(filename: &str, images_dir: &Path) -> Result<(), ImageError> {
    let original_path = images_dir.join(filename);
    if original_path.exists() {
        std::fs::remove_file(&original_path)?;
    }

    // Also delete thumbnail
    let thumb_filename = filename.replace(".png", "_thumb.png");
    let thumb_path = images_dir.join(&thumb_filename);
    if thumb_path.exists() {
        std::fs::remove_file(&thumb_path)?;
    }

    Ok(())
}

/// Get the thumbnail filename for an image
pub fn thumbnail_filename(original: &str) -> String {
    original.replace(".png", "_thumb.png")
}

/// Convert arboard ImageData to a DynamicImage
pub fn arboard_to_dynamic_image(img: &arboard::ImageData) -> Result<DynamicImage, ImageError> {
    // arboard returns RGBA data
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.to_vec())
        .ok_or_else(|| ImageError::DecodeError("Failed to create RGBA image".to_string()))?;

    Ok(DynamicImage::ImageRgba8(rgba))
}

/// Store image from arboard ImageData
pub fn store_arboard_image(
    img: &arboard::ImageData,
    images_dir: &Path,
    max_size: u64,
) -> Result<ImageData, ImageError> {
    // Convert to bytes first to check size
    let dynamic_img = arboard_to_dynamic_image(img)?;

    // Encode to PNG in memory to get actual size
    let mut bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    dynamic_img
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| ImageError::SaveError(e.to_string()))?;

    // Now store it
    store_image(&bytes, images_dir, max_size)
}
