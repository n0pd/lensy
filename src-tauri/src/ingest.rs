use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::ImageFormat;
use serde::Serialize;
use tokio::{fs, task};
use tracing::{debug, info, warn};

use crate::database::queries::{self, PhotoInsert};
use crate::database::Database;
use crate::log_monitor::LogEvent;
use crate::osc::params::CameraSnapshot;
use crate::thumbnail::{generate_thumbnail_with_quality, ThumbnailConfig, ThumbnailQuality};

const EXPECTED_IMAGE_FORMATS: &[ImageFormat] = &[ImageFormat::Png, ImageFormat::Jpeg];

#[derive(Clone, Debug, Serialize)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanPhase {
    Scanning,
    Ingesting,
    Thumbnails,
    Complete,
}

#[derive(Clone, Debug, Serialize)]
pub struct ThumbnailGenerated {
    pub photo_id: i64,
    pub thumbnail_path: String,
}

pub async fn ingest_log_event(
    database: &Database,
    event: &LogEvent,
    snapshot: &CameraSnapshot,
) -> Result<i64> {
    let path = &event.screenshot.local_path;
    let filename = extract_filename(path)?;

    let metadata = match fs::metadata(path).await {
        Ok(meta) => Some(meta),
        Err(err) => {
            warn!(error = %err, file = %path.display(), "Screenshot file missing during ingest");
            None
        }
    };

    let filesize = metadata.as_ref().map(|m| m.len());
    let (width, height) = match image_dimensions(path).await {
        Ok(dimensions) => dimensions
            .map(|(w, h)| (Some(w), Some(h)))
            .unwrap_or((None, None)),
        Err(err) => {
            debug!(error = %err, file = %path.display(), "Failed to read screenshot dimensions");
            (None, None)
        }
    };

    // 2段階サムネイル生成: まずプレビューを即座に生成
    let cache_dir = ThumbnailConfig::default().cache_dir;
    let preview_path = if metadata.is_some() {
        match generate_thumbnail_with_quality(path, ThumbnailQuality::Preview, &cache_dir).await {
            Ok(thumb_path) => Some(thumb_path.to_string_lossy().to_string()),
            Err(err) => {
                warn!(error = %err, file = %path.display(), "Failed to generate preview thumbnail");
                None
            }
        }
    } else {
        None
    };

    let photo = PhotoInsert {
        filepath: path,
        filename: &filename,
        taken_at: event.screenshot.timestamp_utc,
        snapshot,
        filesize,
        width,
        height,
        preview_path: preview_path.as_deref(),
        thumbnail_path: None,  // 標準サムネイルは後で生成
    };

    let photo_id = database.with_connection(|conn| queries::upsert_photo(conn, &photo))?;
    Ok(photo_id)
}

fn extract_filename(path: &Path) -> Result<String> {
    let os_str = path
        .file_name()
        .with_context(|| format!("Screenshot path missing filename: {}", path.display()))?;
    let filename = os_str
        .to_str()
        .with_context(|| format!("Screenshot filename is not valid UTF-8: {}", path.display()))?;
    Ok(filename.to_owned())
}

async fn image_dimensions(path: &Path) -> Result<Option<(u32, u32)>> {
    let path = path.to_owned();
    task::spawn_blocking(move || read_image_dimensions(&path))
        .await
        .context("image dimension task cancelled")?
}

fn read_image_dimensions(path: &Path) -> Result<Option<(u32, u32)>> {
    if !path.exists() {
        return Ok(None);
    }

    match image::io::Reader::open(path) {
        Ok(reader) => {
            let reader = reader.with_guessed_format()?;
            let format = reader.format();
            if let Some(fmt) = format {
                if !EXPECTED_IMAGE_FORMATS.contains(&fmt) {
                    return Ok(None);
                }
            }

            let image = reader.into_dimensions()?;
            Ok(Some(image))
        }
        Err(err) => {
            debug!(error = %err, file = %path.display(), "Unable to open screenshot for dimension detection");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use image::{Rgb, RgbImage};
    use tempfile::tempdir;

    use crate::database::{connection::DatabaseConfig, Database};
    use crate::log_monitor::ScreenshotEvent;
    use crate::osc::params::{CameraSnapshot, NormalizedParameters};

    #[tokio::test]
    async fn ingests_photo_metadata_into_database() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("photos.db");
        let database = Database::open(DatabaseConfig::new(db_path)).expect("open database");

        let image_path = dir.path().join("sample.png");
        let mut image = RgbImage::new(4, 2);
        for pixel in image.pixels_mut() {
            *pixel = Rgb([128, 200, 255]);
        }
        image.save(&image_path).expect("save image");

        let event = LogEvent {
            log_file: dir.path().join("output_log.txt"),
            screenshot: ScreenshotEvent {
                timestamp_utc: Utc.with_ymd_and_hms(2025, 1, 2, 3, 4, 5).single().unwrap(),
                local_path: image_path.clone(),
                raw_line: "mock".to_string(),
            },
        };

        let mut snapshot = CameraSnapshot::default();
        snapshot.normalized = NormalizedParameters {
            zoom: Some(0.5),
            aperture: Some(0.25),
            exposure: None,
            distance: None,
        };

        let photo_id = ingest_log_event(&database, &event, &snapshot)
            .await
            .expect("ingest succeeds");

        let record = database
            .with_connection(|conn| queries::get_photo_by_id(conn, photo_id))
            .expect("query");

        let record = record.expect("photo present");
        assert_eq!(record.filepath, image_path);
        assert_eq!(record.filename, "sample.png");
        assert_eq!(record.metadata.width, Some(4));
        assert_eq!(record.metadata.height, Some(2));
    }

    #[test]
    fn validates_vrchat_date_folder_format() {
        // Valid formats
        assert!(is_valid_vrchat_date_folder("2025-01"));
        assert!(is_valid_vrchat_date_folder("2024-12"));
        assert!(is_valid_vrchat_date_folder("2023-06"));
        
        // Invalid formats
        assert!(!is_valid_vrchat_date_folder("2025-1")); // Single digit month
        assert!(!is_valid_vrchat_date_folder("25-01")); // Two digit year
        assert!(!is_valid_vrchat_date_folder("2025-13")); // Invalid month
        assert!(!is_valid_vrchat_date_folder("2025-00")); // Invalid month
        assert!(!is_valid_vrchat_date_folder("2025_01")); // Wrong separator
        assert!(!is_valid_vrchat_date_folder("Screenshots")); // Random name
        assert!(!is_valid_vrchat_date_folder("backup")); // Random name
        assert!(!is_valid_vrchat_date_folder("2025-01-15")); // Too long (includes day)
    }
}

/// Scans the VRChat photos directory for undetected photos and ingests them
/// VRChat stores photos in subdirectories like VRChat/yyyy-MM/
/// 
/// # Arguments
/// * `emit_progress` - Optional callback to emit progress updates
pub async fn scan_and_ingest_undetected_photos_with_progress<F>(
    database: &Database,
    photos_dir: &Path,
    emit_progress: Option<F>,
) -> Result<usize>
where
    F: Fn(ScanProgress) + Send + Sync,
{
    info!(
        directory = %photos_dir.display(),
        "Starting scan for undetected photos"
    );

    // Phase 1: Scanning for files
    if let Some(ref emitter) = emit_progress {
        emitter(ScanProgress {
            phase: ScanPhase::Scanning,
            current: 0,
            total: 0,
            message: "Scanning directories...".to_string(),
        });
    }

    // Get all filepaths already in database
    let existing_paths = database
        .with_connection(|conn| queries::get_all_photo_filepaths(conn))
        .context("Failed to fetch existing photo filepaths from database")?;

    // Recursively scan directory for PNG and JPG files
    let undetected_files = scan_directory_recursive(photos_dir, &existing_paths).await?;
    let total_files = undetected_files.len();

    info!(
        count = total_files,
        "Found undetected photo files"
    );

    if total_files == 0 {
        if let Some(ref emitter) = emit_progress {
            emitter(ScanProgress {
                phase: ScanPhase::Complete,
                current: 0,
                total: 0,
                message: "No new photos found".to_string(),
            });
        }
        return Ok(0);
    }

    // Phase 2: Ingesting photos (without thumbnails)
    if let Some(ref emitter) = emit_progress {
        emitter(ScanProgress {
            phase: ScanPhase::Ingesting,
            current: 0,
            total: total_files,
            message: format!("Ingesting {} photos...", total_files),
        });
    }

    let mut ingested_count = 0;

    for (idx, photo_path) in undetected_files.iter().enumerate() {
        match ingest_undetected_photo_without_thumbnail(database, photo_path).await {
            Ok(photo_id) => {
                ingested_count += 1;
                debug!(photo_id, file = %photo_path.display(), "Successfully ingested undetected photo");
                
                if let Some(ref emitter) = emit_progress {
                    if (idx + 1) % 10 == 0 || idx + 1 == total_files {
                        emitter(ScanProgress {
                            phase: ScanPhase::Ingesting,
                            current: idx + 1,
                            total: total_files,
                            message: format!("Ingested {}/{} photos", idx + 1, total_files),
                        });
                    }
                }
            }
            Err(err) => {
                warn!(
                    error = %err,
                    file = %photo_path.display(),
                    "Failed to ingest undetected photo"
                );
            }
        }
    }

    if let Some(ref emitter) = emit_progress {
        emitter(ScanProgress {
            phase: ScanPhase::Complete,
            current: ingested_count,
            total: ingested_count,
            message: format!("Completed: {} photos ingested", ingested_count),
        });
    }

    info!(ingested = ingested_count, "Completed photo ingestion");
    Ok(ingested_count)
}

/// Legacy function without progress reporting
pub async fn scan_and_ingest_undetected_photos(
    database: &Database,
    photos_dir: &Path,
) -> Result<usize> {
    scan_and_ingest_undetected_photos_with_progress(database, photos_dir, None::<fn(ScanProgress)>).await
}

/// Recursively scans a directory and its subdirectories for photo files
fn scan_directory_recursive<'a>(
    dir: &'a Path,
    existing_paths: &'a std::collections::HashSet<PathBuf>,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<PathBuf>>> + Send + 'a>> {
    Box::pin(async move {
        let mut undetected_files = Vec::new();
        let mut entries = fs::read_dir(dir)
            .await
            .with_context(|| format!("Failed to read directory: {}", dir.display()))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .context("Failed to read directory entry")?
        {
            let path = entry.path();
            let metadata = match fs::metadata(&path).await {
                Ok(meta) => meta,
                Err(_) => continue, // Skip files we can't read
            };

            if metadata.is_dir() {
                // Check if directory name matches yyyy-MM format (e.g., 2025-01)
                if let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) {
                    if is_valid_vrchat_date_folder(dir_name) {
                        // Recursively scan yyyy-MM subdirectory
                        match scan_directory_recursive(&path, existing_paths).await {
                            Ok(mut sub_files) => undetected_files.append(&mut sub_files),
                            Err(err) => {
                                warn!(
                                    error = %err,
                                    directory = %path.display(),
                                    "Failed to scan subdirectory, skipping"
                                );
                            }
                        }
                    } else {
                        debug!(
                            directory = %path.display(),
                            "Skipping directory (not yyyy-MM format)"
                        );
                    }
                }
            } else if metadata.is_file() {
                // Check file extension
                if let Some(ext) = path.extension() {
                    let ext_lower = ext.to_string_lossy().to_lowercase();
                    if ext_lower == "png" || ext_lower == "jpg" || ext_lower == "jpeg" {
                        // Check if already in database
                        if !existing_paths.contains(&path) {
                            undetected_files.push(path);
                        }
                    }
                }
            }
        }

        Ok(undetected_files)
    })
}

/// Checks if a directory name matches VRChat's yyyy-MM format
fn is_valid_vrchat_date_folder(dir_name: &str) -> bool {
    // Check format: exactly "yyyy-MM" (e.g., "2025-01")
    if dir_name.len() != 7 {
        return false;
    }

    let parts: Vec<&str> = dir_name.split('-').collect();
    if parts.len() != 2 {
        return false;
    }

    // Check if year is 4 digits and month is 2 digits
    if parts[0].len() != 4 || parts[1].len() != 2 {
        return false;
    }

    // Check if both parts are numeric
    if !parts[0].chars().all(|c| c.is_ascii_digit()) || !parts[1].chars().all(|c| c.is_ascii_digit()) {
        return false;
    }

    // Validate month range (01-12)
    if let Ok(month) = parts[1].parse::<u32>() {
        month >= 1 && month <= 12
    } else {
        false
    }
}

/// Ingests a single undetected photo without OSC data
/// This version includes thumbnail generation (kept for backward compatibility)
#[allow(dead_code)]
async fn ingest_undetected_photo(database: &Database, path: &Path) -> Result<i64> {
    let filename = extract_filename(path)?;

    let metadata = fs::metadata(path)
        .await
        .with_context(|| format!("Failed to read file metadata: {}", path.display()))?;

    let filesize = Some(metadata.len());

    // Get image dimensions
    let (width, height) = match image_dimensions(path).await {
        Ok(dimensions) => dimensions
            .map(|(w, h)| (Some(w), Some(h)))
            .unwrap_or((None, None)),
        Err(err) => {
            debug!(error = %err, file = %path.display(), "Failed to read image dimensions");
            (None, None)
        }
    };

    // Generate preview thumbnail immediately
    let cache_dir = ThumbnailConfig::default().cache_dir;
    let preview_path = match generate_thumbnail_with_quality(path, ThumbnailQuality::Preview, &cache_dir).await {
        Ok(thumb_path) => Some(thumb_path.to_string_lossy().to_string()),
        Err(err) => {
            warn!(error = %err, file = %path.display(), "Failed to generate preview thumbnail");
            None
        }
    };

    // Use file modified time as taken_at timestamp
    let taken_at = metadata
        .modified()
        .context("Failed to get file modified time")?
        .into();

    // Create a default camera snapshot (no OSC data available)
    let snapshot = CameraSnapshot::default();

    let photo = PhotoInsert {
        filepath: path,
        filename: &filename,
        taken_at,
        snapshot: &snapshot,
        filesize,
        width,
        height,
        preview_path: preview_path.as_deref(),
        thumbnail_path: None,  // Standard thumbnail generated later
    };

    let photo_id = database.with_connection(|conn| queries::upsert_photo(conn, &photo))?;
    Ok(photo_id)
}

/// Ingests a single undetected photo without generating any thumbnails
/// All thumbnail generation is deferred for better performance
async fn ingest_undetected_photo_without_thumbnail(database: &Database, path: &Path) -> Result<i64> {
    let filename = extract_filename(path)?;

    let metadata = fs::metadata(path)
        .await
        .with_context(|| format!("Failed to read file metadata: {}", path.display()))?;

    let filesize = Some(metadata.len());

    // Get image dimensions
    let (width, height) = match image_dimensions(path).await {
        Ok(dimensions) => dimensions
            .map(|(w, h)| (Some(w), Some(h)))
            .unwrap_or((None, None)),
        Err(err) => {
            debug!(error = %err, file = %path.display(), "Failed to read image dimensions");
            (None, None)
        }
    };

    // Use file modified time as taken_at timestamp
    let taken_at = metadata
        .modified()
        .context("Failed to get file modified time")?
        .into();

    // Create a default camera snapshot (no OSC data available)
    let snapshot = CameraSnapshot::default();

    let photo = PhotoInsert {
        filepath: path,
        filename: &filename,
        taken_at,
        snapshot: &snapshot,
        filesize,
        width,
        height,
        preview_path: None,
        thumbnail_path: None,
    };

    let photo_id = database.with_connection(|conn| queries::upsert_photo(conn, &photo))?;
    Ok(photo_id)
}

