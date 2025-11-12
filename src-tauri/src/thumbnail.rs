use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::imageops::FilterType;
use image::DynamicImage;
use tokio::fs;
use tracing::{debug, info, warn};

/// Thumbnail quality presets for the 3-stage thumbnail generation system.
/// 
/// - **Preview**: Fast-loading 64x64 placeholder images at quality 60
/// - **Standard**: High-quality 200x200 thumbnails at quality 85
#[derive(Clone, Debug)]
pub enum ThumbnailQuality {
    /// Low-quality preview: 64x64 pixels, JPEG quality 60
    /// Used for instant display while standard thumbnails are generated
    Preview,
    
    /// Standard quality: 200x200 pixels, JPEG quality 85
    /// Used for final display in the photo grid
    Standard,
}

impl ThumbnailQuality {
    /// Returns the pixel dimensions (width, height) for this quality level.
    /// 
    /// # Returns
    /// - Preview: (64, 64)
    /// - Standard: (200, 200)
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            ThumbnailQuality::Preview => (64, 64),
            ThumbnailQuality::Standard => (200, 200),
        }
    }
    
    /// Returns the JPEG compression quality (1-100) for this quality level.
    /// 
    /// # Returns
    /// - Preview: 60 (lower quality, smaller file size)
    /// - Standard: 85 (higher quality, balanced file size)
    pub fn quality(&self) -> u8 {
        match self {
            ThumbnailQuality::Preview => 60,
            ThumbnailQuality::Standard => 85,
        }
    }
    
    /// Returns the filename suffix used to differentiate thumbnail types.
    /// 
    /// # Returns
    /// - Preview: "_preview"
    /// - Standard: "" (no suffix)
    pub fn filename_suffix(&self) -> &str {
        match self {
            ThumbnailQuality::Preview => "_preview",
            ThumbnailQuality::Standard => "",
        }
    }
}

/// Default thumbnail dimensions for standard quality.
const THUMBNAIL_WIDTH: u32 = 200;
const THUMBNAIL_HEIGHT: u32 = 200;

/// Configuration for thumbnail generation.
/// 
/// Defines output dimensions, JPEG quality, and the cache directory where
/// thumbnails are stored. Defaults to LOCALAPPDATA/Lensy/thumbnails on Windows.
#[derive(Clone, Debug)]
pub struct ThumbnailConfig {
    pub width: u32,
    pub height: u32,
    pub quality: u8,
    pub cache_dir: PathBuf,
}

impl Default for ThumbnailConfig {
    fn default() -> Self {
        let cache_dir = std::env::var("LOCALAPPDATA")
            .map(|base| PathBuf::from(base).join("Lensy").join("thumbnails"))
            .unwrap_or_else(|_| PathBuf::from("./thumbnails"));

        Self {
            width: THUMBNAIL_WIDTH,
            height: THUMBNAIL_HEIGHT,
            quality: 85,
            cache_dir,
        }
    }
}

/// Generates a thumbnail for an image file with the specified quality level.
/// 
/// This is the core thumbnail generation function used throughout the app.
/// It creates a resized JPEG thumbnail with the dimensions and quality
/// specified by the `ThumbnailQuality` enum.
/// 
/// # Arguments
/// * `source_path` - Path to the original image file
/// * `quality` - Quality preset (Preview or Standard)
/// * `cache_dir` - Directory where the thumbnail will be saved
/// 
/// # Returns
/// The path to the generated thumbnail file.
/// 
/// # Behavior
/// - Creates the cache directory if it doesn't exist
/// - Skips generation if thumbnail already exists (cached)
/// - Uses Lanczos3 filtering for high-quality resizing
/// - Saves as JPEG with quality level from `ThumbnailQuality`
/// - Uses async tasks for blocking I/O operations
/// 
/// # Errors
/// Returns an error if:
/// - The source image cannot be opened
/// - The cache directory cannot be created
/// - The thumbnail file cannot be written
pub async fn generate_thumbnail_with_quality(
    source_path: &Path,
    quality: ThumbnailQuality,
    cache_dir: &Path,
) -> Result<PathBuf> {
    // Ensure cache directory exists
    fs::create_dir_all(cache_dir)
        .await
        .context("Failed to create thumbnail cache directory")?;

    // Generate thumbnail filename based on source file hash and quality
    let thumbnail_filename = generate_thumbnail_filename_with_quality(source_path, &quality)?;
    let thumbnail_path = cache_dir.join(&thumbnail_filename);

    // Check if thumbnail already exists
    if thumbnail_path.exists() {
        debug!(
            source = %source_path.display(),
            thumbnail = %thumbnail_path.display(),
            quality = ?quality,
            "Thumbnail already exists"
        );
        return Ok(thumbnail_path);
    }

    let (width, height) = quality.dimensions();
    let jpeg_quality = quality.quality();

    // Load and resize image
    let img = tokio::task::spawn_blocking({
        let source_path = source_path.to_owned();
        move || -> Result<DynamicImage> {
            let img = image::open(&source_path)
                .with_context(|| format!("Failed to open image: {}", source_path.display()))?;

            let thumbnail = img.resize(
                width,
                height,
                FilterType::Lanczos3,
            );

            Ok(thumbnail)
        }
    })
    .await
    .context("Thumbnail generation task failed")??;

    // Save thumbnail with specific quality
    tokio::task::spawn_blocking({
        let thumbnail_path = thumbnail_path.clone();
        move || -> Result<()> {
            let mut output = std::fs::File::create(&thumbnail_path)
                .context("Failed to create thumbnail file")?;
            
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut output, jpeg_quality);
            encoder.encode(
                img.as_bytes(),
                img.width(),
                img.height(),
                img.color(),
            )
            .context("Failed to encode thumbnail")?;

            Ok(())
        }
    })
    .await
    .context("Thumbnail save task failed")??;

    info!(
        source = %source_path.display(),
        thumbnail = %thumbnail_path.display(),
        quality = ?quality,
        size = format!("{}x{}", width, height),
        "Generated thumbnail"
    );

    Ok(thumbnail_path)
}

/// Generates a standard quality thumbnail for an image file.
/// 
/// This is a convenience wrapper around `generate_thumbnail_with_quality`
/// that uses the Standard quality preset. For more control over quality,
/// use `generate_thumbnail_with_quality` directly.
/// 
/// # Arguments
/// * `source_path` - Path to the original image file
/// * `config` - Thumbnail configuration (dimensions, quality, cache directory)
/// 
/// # Returns
/// The path to the generated thumbnail file.
pub async fn generate_thumbnail(
    source_path: &Path,
    config: &ThumbnailConfig,
) -> Result<PathBuf> {
    generate_thumbnail_with_quality(
        source_path,
        ThumbnailQuality::Standard,
        &config.cache_dir,
    )
    .await
}

/// Generates a unique filename for a thumbnail based on the source image path.
/// 
/// The filename is a hash of the source path plus a quality suffix, ensuring:
/// - Same source image always gets the same thumbnail filename
/// - Different quality levels get different filenames
/// - No file system path length limitations
/// 
/// # Arguments
/// * `source_path` - Path to the original image
/// * `quality` - Quality level that determines the suffix
/// 
/// # Returns
/// A filename in the format: `{hash}{suffix}.jpg`
/// - Preview: `abc123_preview.jpg`
/// - Standard: `abc123.jpg`
fn generate_thumbnail_filename_with_quality(source_path: &Path, quality: &ThumbnailQuality) -> Result<String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let path_str = source_path
        .to_str()
        .context("Invalid path encoding")?;

    let mut hasher = DefaultHasher::new();
    path_str.hash(&mut hasher);
    let hash = hasher.finish();

    let suffix = quality.filename_suffix();
    Ok(format!("{:x}{}.jpg", hash, suffix))
}

/// Legacy function for generating standard quality thumbnail filenames.
/// Maintained for backward compatibility.
fn generate_thumbnail_filename(source_path: &Path) -> Result<String> {
    generate_thumbnail_filename_with_quality(source_path, &ThumbnailQuality::Standard)
}

/// Checks if a standard quality thumbnail already exists for the given source file.
/// 
/// # Arguments
/// * `source_path` - Path to the original image
/// * `config` - Thumbnail configuration containing the cache directory
/// 
/// # Returns
/// - `Some(PathBuf)` if the thumbnail exists
/// - `None` if the thumbnail doesn't exist
pub async fn thumbnail_exists(source_path: &Path, config: &ThumbnailConfig) -> Result<Option<PathBuf>> {
    let thumbnail_filename = generate_thumbnail_filename(source_path)?;
    let thumbnail_path = config.cache_dir.join(&thumbnail_filename);

    if thumbnail_path.exists() {
        Ok(Some(thumbnail_path))
    } else {
        Ok(None)
    }
}

/// Delete thumbnail for a source file
pub async fn delete_thumbnail(source_path: &Path, config: &ThumbnailConfig) -> Result<()> {
    if let Some(thumbnail_path) = thumbnail_exists(source_path, config).await? {
        fs::remove_file(&thumbnail_path)
            .await
            .with_context(|| format!("Failed to delete thumbnail: {}", thumbnail_path.display()))?;
        info!(
            source = %source_path.display(),
            thumbnail = %thumbnail_path.display(),
            "Deleted thumbnail"
        );
    }
    Ok(())
}

/// Clean up orphaned thumbnails (thumbnails whose source files no longer exist)
pub async fn cleanup_orphaned_thumbnails(
    valid_paths: &[PathBuf],
    config: &ThumbnailConfig,
) -> Result<usize> {
    let mut removed_count = 0;

    let mut entries = fs::read_dir(&config.cache_dir)
        .await
        .context("Failed to read thumbnail cache directory")?;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        // Try to find corresponding source file
        let is_orphaned = !valid_paths.iter().any(|source_path| {
            if let Ok(filename) = generate_thumbnail_filename(source_path) {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name == filename)
                    .unwrap_or(false)
            } else {
                false
            }
        });

        if is_orphaned {
            if let Err(err) = fs::remove_file(&path).await {
                warn!(
                    path = %path.display(),
                    error = %err,
                    "Failed to remove orphaned thumbnail"
                );
            } else {
                debug!(path = %path.display(), "Removed orphaned thumbnail");
                removed_count += 1;
            }
        }
    }

    if removed_count > 0 {
        info!(count = removed_count, "Cleaned up orphaned thumbnails");
    }

    Ok(removed_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_thumbnail_filename() {
        let path = Path::new("C:\\Users\\Test\\Pictures\\photo.png");
        let filename = generate_thumbnail_filename(path).unwrap();
        assert!(filename.ends_with(".jpg"));
        assert_eq!(filename.len(), 16 + 4); // 16 hex chars + ".jpg"
    }
    
    #[test]
    fn test_generate_thumbnail_filename_with_quality() {
        let path = Path::new("C:\\Users\\Test\\Pictures\\photo.png");
        let preview_filename = generate_thumbnail_filename_with_quality(path, &ThumbnailQuality::Preview).unwrap();
        let standard_filename = generate_thumbnail_filename_with_quality(path, &ThumbnailQuality::Standard).unwrap();
        
        assert!(preview_filename.ends_with("_preview.jpg"));
        assert!(standard_filename.ends_with(".jpg"));
        assert!(!standard_filename.contains("_preview"));
    }
}
