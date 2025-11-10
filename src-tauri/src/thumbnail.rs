use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::imageops::FilterType;
use image::DynamicImage;
use tokio::fs;
use tracing::{debug, info, warn};

/// Default thumbnail dimensions
const THUMBNAIL_WIDTH: u32 = 400;
const THUMBNAIL_HEIGHT: u32 = 400;

/// Thumbnail generation configuration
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

/// Generate a thumbnail for an image file
pub async fn generate_thumbnail(
    source_path: &Path,
    config: &ThumbnailConfig,
) -> Result<PathBuf> {
    // Ensure cache directory exists
    fs::create_dir_all(&config.cache_dir)
        .await
        .context("Failed to create thumbnail cache directory")?;

    // Generate thumbnail filename based on source file hash
    let thumbnail_filename = generate_thumbnail_filename(source_path)?;
    let thumbnail_path = config.cache_dir.join(&thumbnail_filename);

    // Check if thumbnail already exists
    if thumbnail_path.exists() {
        debug!(
            source = %source_path.display(),
            thumbnail = %thumbnail_path.display(),
            "Thumbnail already exists"
        );
        return Ok(thumbnail_path);
    }

    // Load and resize image
    let img = tokio::task::spawn_blocking({
        let source_path = source_path.to_owned();
        let config = config.clone();
        move || -> Result<DynamicImage> {
            let img = image::open(&source_path)
                .with_context(|| format!("Failed to open image: {}", source_path.display()))?;

            let thumbnail = img.resize(
                config.width,
                config.height,
                FilterType::Lanczos3,
            );

            Ok(thumbnail)
        }
    })
    .await
    .context("Thumbnail generation task failed")??;

    // Save thumbnail
    let thumbnail_path_clone = thumbnail_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        img.save(&thumbnail_path_clone)
            .with_context(|| format!("Failed to save thumbnail: {}", thumbnail_path_clone.display()))?;
        Ok(())
    })
    .await
    .context("Thumbnail save task failed")??;

    info!(
        source = %source_path.display(),
        thumbnail = %thumbnail_path.display(),
        "Generated thumbnail"
    );

    Ok(thumbnail_path)
}

/// Generate thumbnail filename from source path
fn generate_thumbnail_filename(source_path: &Path) -> Result<String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let path_str = source_path
        .to_str()
        .context("Invalid path encoding")?;

    let mut hasher = DefaultHasher::new();
    path_str.hash(&mut hasher);
    let hash = hasher.finish();

    let extension = source_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("jpg");

    Ok(format!("{:x}.{}", hash, extension))
}

/// Check if a thumbnail exists for a given source file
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
        assert!(filename.ends_with(".png"));
        assert_eq!(filename.len(), 16 + 4); // 16 hex chars + ".png"
    }
}
