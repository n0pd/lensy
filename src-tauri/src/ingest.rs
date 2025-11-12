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

/// Expected image formats for VRChat screenshots.
const EXPECTED_IMAGE_FORMATS: &[ImageFormat] = &[ImageFormat::Png, ImageFormat::Jpeg];

/// Progress information for photo scanning operations.
#[derive(Clone, Debug, Serialize)]
pub struct ScanProgress {
    pub phase: ScanPhase,
    pub current: usize,
    pub total: usize,
    pub message: String,
}

/// Phases of the photo scanning process.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanPhase {
    /// Scanning the file system for photos
    Scanning,
    /// Ingesting photos into the database
    Ingesting,
    /// Generating thumbnails
    Thumbnails,
    /// Scan complete
    Complete,
}

/// Event payload for thumbnail generation completion.
#[derive(Clone, Debug, Serialize)]
pub struct ThumbnailGenerated {
    pub photo_id: i64,
    pub thumbnail_path: String,
}

/// Ingests a VRChat screenshot into the database with camera parameters.
/// 
/// This is the primary ingestion function called when a new screenshot is detected
/// via log monitoring. It correlates the log event with OSC camera snapshot data.
/// 
/// Generates a low-quality preview thumbnail immediately for fast display.
/// Standard quality thumbnails are generated later via background tasks.
/// 
/// # Arguments
/// * `database` - Database connection
/// * `event` - Log event containing screenshot path and timestamp
/// * `snapshot` - Camera parameters captured via OSC at screenshot time
/// 
/// # Returns
/// The database ID of the inserted/updated photo record.
/// 
/// # Behavior
/// - Extracts filename from path
/// - Reads file metadata (size, dimensions)
/// - Generates preview thumbnail (64x64, quality 60)
/// - Inserts or updates photo record in database
/// - Does NOT generate standard thumbnail (deferred to background task)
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

/// Extracts the filename component from a file path.
/// 
/// # Errors
/// Returns an error if the path has no filename or contains invalid UTF-8.
fn extract_filename(path: &Path) -> Result<String> {
    let os_str = path
        .file_name()
        .with_context(|| format!("Screenshot path missing filename: {}", path.display()))?;
    let filename = os_str
        .to_str()
        .with_context(|| format!("Screenshot filename is not valid UTF-8: {}", path.display()))?;
    Ok(filename.to_owned())
}

/// Reads image dimensions asynchronously using a blocking task.
/// 
/// # Returns
/// - `Some((width, height))` if the image exists and can be read
/// - `None` if the file doesn't exist or isn't a valid image
async fn image_dimensions(path: &Path) -> Result<Option<(u32, u32)>> {
    let path = path.to_owned();
    task::spawn_blocking(move || read_image_dimensions(&path))
        .await
        .context("image dimension task cancelled")?
}

/// Reads image dimensions from a file, validating the format.
/// 
/// Only accepts PNG and JPEG formats (VRChat screenshot formats).
/// Returns None for missing files or unsupported formats.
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

/// Scans the VRChat photos directory for undetected photos and ingests them.
/// 
/// VRChat stores photos in dated subdirectories with the format `YYYY-MM/`.
/// This function recursively scans these directories, identifies photos not
/// yet in the database, and ingests them WITHOUT generating thumbnails.
/// 
/// Thumbnail generation is handled separately by background tasks for better
/// performance and responsiveness.
/// 
/// # Arguments
/// * `database` - Database connection
/// * `photos_dir` - Root VRChat photos directory (e.g., `Pictures/VRChat`)
/// * `emit_progress` - Optional callback for progress updates to UI
/// 
/// # Returns
/// The number of photos successfully ingested.
/// 
/// # Behavior
/// - Validates directory names match `YYYY-MM` format
/// - Filters out already-ingested photos via database lookup
/// - Ingests only metadata and preview thumbnails
/// - Emits progress events during scanning and ingestion phases
/// - Does NOT generate standard thumbnails (deferred to separate commands)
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

/// Legacy wrapper for photo scanning without progress callbacks.
/// 
/// For new code, prefer `scan_and_ingest_undetected_photos_with_progress`.
pub async fn scan_and_ingest_undetected_photos(
    database: &Database,
    photos_dir: &Path,
) -> Result<usize> {
    scan_and_ingest_undetected_photos_with_progress(database, photos_dir, None::<fn(ScanProgress)>).await
}

/// Recursively scans a directory tree for undetected photo files.
/// 
/// Filters out:
/// - Files already in the database (via `existing_paths` lookup)
/// - Non-image files
/// - Files in invalid directory structures
/// 
/// # Arguments
/// * `dir` - Root directory to scan
/// * `existing_paths` - Set of file paths already in the database
/// 
/// # Returns
/// A vector of paths to undetected photo files.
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

/// Validates whether a directory name matches VRChat's date folder format.
/// 
/// VRChat organizes screenshots in folders named `YYYY-MM` (e.g., "2025-01").
/// This function ensures we only scan valid date folders.
/// 
/// # Arguments
/// * `dir_name` - Directory name to validate
/// 
/// # Returns
/// `true` if the name matches `YYYY-MM` format with valid month (01-12).
/// 
/// # Examples
/// - Valid: "2025-01", "2024-12", "2023-06"
/// - Invalid: "2025-1" (single digit), "25-01" (two digit year), "Screenshots"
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

/// [DEPRECATED] Ingests a single photo with immediate preview thumbnail generation.
/// 
/// This function generates a preview thumbnail during ingestion, which can slow down
/// bulk scanning operations. Kept for backward compatibility but not recommended.
/// 
/// For new code, use `ingest_undetected_photo_without_thumbnail` instead, which
/// defers all thumbnail generation to background tasks.
/// 
/// # Arguments
/// * `database` - Database connection
/// * `path` - Path to the photo file
/// 
/// # Returns
/// The database ID of the inserted photo record.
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

/// Ingests a single undetected photo into the database WITHOUT generating thumbnails.
/// 
/// This is the preferred ingestion function for bulk scanning operations.
/// It registers the photo in the database immediately but defers all thumbnail
/// generation to separate background tasks, significantly improving scan performance.
/// 
/// Since the photo wasn't captured via VRChat log monitoring, there's no OSC
/// camera data available. Uses default camera parameters and file modified time
/// as the timestamp.
/// 
/// # Arguments
/// * `database` - Database connection
/// * `path` - Path to the photo file
/// 
/// # Returns
/// The database ID of the inserted photo record.
/// 
/// # Behavior
/// - Reads file metadata (size, dimensions, modified time)
/// - Creates default camera snapshot (no OSC data)
/// - Inserts photo record with NULL preview_path and thumbnail_path
/// - Does NOT generate any thumbnails (deferred to `generate_previews` command)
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

