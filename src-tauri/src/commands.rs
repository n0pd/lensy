use anyhow::anyhow;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::config::AppConfig;
use crate::database::queries;
use crate::database::queries::{FileMetadata, PhotoRecord, TagRecord};
use crate::log_monitor::LogEvent;
use crate::osc::params::{
    CameraSettings, CameraSnapshot, ComputedParameters, NormalizedParameters, RangeParameters,
};
use crate::state::{AppState, MonitoringStatus};

/// Default pagination limit for photo queries.
const DEFAULT_PHOTO_LIMIT: usize = 50;

/// Result type for all Tauri commands, wrapping errors in a serializable format.
pub type CommandResult<T> = std::result::Result<T, CommandError>;

/// Error type for Tauri command results.
/// Provides a serializable error message that can be sent to the frontend.
#[derive(Debug, Serialize)]
pub struct CommandError {
    pub message: String,
}

impl CommandError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<anyhow::Error> for CommandError {
    fn from(err: anyhow::Error) -> Self {
        Self::new(err.to_string())
    }
}

/// Photo summary data transfer object for frontend display.
/// Contains all camera parameters and metadata for a single photo.
#[derive(Debug, Serialize)]
pub struct PhotoSummary {
    pub id: i64,
    pub filename: String,
    pub filepath: String,
    pub taken_at: String,
    pub normalized: NormalizedParameters,
    pub ranges: RangeParameters,
    pub computed: ComputedParameters,
    pub settings: CameraSettings,
    pub metadata: FileMetadataDto,
    pub preview_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Photo detail response including associated tags.
#[derive(Debug, Serialize)]
pub struct PhotoDetail {
    pub photo: PhotoSummary,
    pub tags: Vec<TagDto>,
}

/// Tag data transfer object.
#[derive(Debug, Serialize)]
pub struct TagDto {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: String,
}

/// File metadata DTO containing image dimensions and file size.
#[derive(Debug, Serialize)]
pub struct FileMetadataDto {
    pub filesize: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Log event DTO for VRChat screenshot detection events.
#[derive(Debug, Serialize)]
pub struct LogEventDto {
    pub log_file: String,
    pub screenshot_path: String,
    pub captured_at: String,
}

/// Monitoring status DTO showing current state of background services.
#[derive(Debug, Serialize)]
pub struct MonitoringStatusDto {
    pub osc_running: bool,
    pub osc_local_addr: Option<String>,
    pub log_running: bool,
    pub log_directory: String,
}

/// Paginated photos response with total count and pagination flag.
#[derive(Debug, Serialize)]
pub struct PhotosResponse {
    pub photos: Vec<PhotoSummary>,
    pub total_count: i64,
    pub has_more: bool,
}

/// Retrieves a paginated list of photos with metadata.
/// 
/// Filters out photos whose files no longer exist on disk.
/// Returns total count for pagination UI and a flag indicating if more records exist.
/// 
/// # Arguments
/// * `limit` - Maximum number of photos to return (defaults to 50)
/// * `offset` - Number of records to skip for pagination (defaults to 0)
#[tauri::command]
pub fn get_photos(
    state: State<'_, AppState>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> CommandResult<PhotosResponse> {
    use std::path::Path;
    
    let limit = limit.unwrap_or(DEFAULT_PHOTO_LIMIT);
    let offset = offset.unwrap_or(0);
    
    // Get total count first
    let total_count = state
        .database()
        .with_connection(|conn| queries::count_photos(conn))
        .map_err(CommandError::from)?;
    
    let records = state
        .database()
        .with_connection(|conn| queries::list_recent_photos_paginated(conn, limit, offset))
        .map_err(CommandError::from)?;

    let records_count = records.len();
    
    tracing::info!(
        "get_photos: fetched {} records from database (limit={}, offset={}, total={})",
        records_count,
        limit,
        offset,
        total_count
    );

    // Filter out photos whose files don't exist
    let existing_photos: Vec<PhotoSummary> = records
        .into_iter()
        .filter(|record| {
            let path = Path::new(&record.filepath);
            let exists = path.exists();
            if !exists {
                tracing::debug!("Photo file does not exist: {}", record.filepath.display());
            }
            exists
        })
        .map(PhotoSummary::from)
        .collect();

    tracing::info!(
        "get_photos: returning {} existing photos (filtered from {} records)",
        existing_photos.len(),
        records_count
    );
    
    // Check if there are more records in database beyond current offset
    let has_more = (offset as i64) + (records_count as i64) < total_count;

    Ok(PhotosResponse {
        photos: existing_photos,
        total_count,
        has_more,
    })
}

/// Returns the total count of photos in the database.
#[tauri::command]
pub fn get_photos_count(state: State<'_, AppState>) -> CommandResult<i64> {
    let count = state
        .database()
        .with_connection(|conn| queries::count_photos(conn))
        .map_err(CommandError::from)?;
    Ok(count)
}

/// Photo statistics DTO for dashboard display.
#[derive(Debug, Serialize)]
pub struct PhotoStatsDto {
    pub total_count: i64,
    pub total_size: i64,
    pub recent_count: i64,
    pub thumbnail_count: i64,
}

/// Retrieves aggregate statistics about the photo library.
/// Includes total count, storage size, recent photos count, and thumbnail count.
#[tauri::command]
pub fn get_photo_stats(state: State<'_, AppState>) -> CommandResult<PhotoStatsDto> {
    let stats = state
        .database()
        .with_connection(|conn| queries::get_photo_stats(conn))
        .map_err(CommandError::from)?;
    
    Ok(PhotoStatsDto {
        total_count: stats.total_count,
        total_size: stats.total_size,
        recent_count: stats.recent_count,
        thumbnail_count: stats.thumbnail_count,
    })
}

#[tauri::command]
pub fn get_photo_detail(state: State<'_, AppState>, photo_id: i64) -> CommandResult<PhotoDetail> {
    let (record, tags) = state
        .database()
        .with_connection(|conn| {
            let record = queries::get_photo_by_id(conn, photo_id)?
                .ok_or_else(|| anyhow!("photo not found: {photo_id}"))?;
            let tags = queries::tags_for_photo(conn, photo_id)?;
            Ok::<_, anyhow::Error>((record, tags))
        })
        .map_err(CommandError::from)?;

    Ok(PhotoDetail {
        photo: PhotoSummary::from(record),
        tags: tags.into_iter().map(TagDto::from).collect(),
    })
}

#[tauri::command]
pub fn get_tags(state: State<'_, AppState>) -> CommandResult<Vec<TagDto>> {
    let tags = state
        .database()
        .with_connection(|conn| queries::list_tags(conn))
        .map_err(CommandError::from)?;

    Ok(tags.into_iter().map(TagDto::from).collect())
}

#[tauri::command]
pub fn create_tag(
    state: State<'_, AppState>,
    name: String,
    color: Option<String>,
) -> CommandResult<TagDto> {
    if name.trim().is_empty() {
        return Err(CommandError::new("tag name must not be empty"));
    }

    let tag = state
        .database()
        .with_connection(|conn| {
            let id = queries::upsert_tag(conn, &name, color.as_deref())?;
            queries::get_tag_by_id(conn, id)
        })
        .map_err(CommandError::from)?
        .ok_or_else(|| CommandError::new("failed to fetch tag after creation"))?;

    Ok(TagDto::from(tag))
}

#[derive(Debug, Deserialize)]
pub struct UpdateTagPayload {
    pub name: Option<String>,
    pub color: Option<String>,
}

#[tauri::command]
pub fn update_tag(
    state: State<'_, AppState>,
    tag_id: i64,
    payload: UpdateTagPayload,
) -> CommandResult<TagDto> {
    if payload.name.is_none() && payload.color.is_none() {
        return Err(CommandError::new("no tag updates supplied"));
    }

    if payload
        .name
        .as_deref()
        .map(str::trim)
        .is_some_and(str::is_empty)
        || payload
            .color
            .as_deref()
            .map(str::trim)
            .is_some_and(str::is_empty)
    {
        return Err(CommandError::new(
            "tag updates must not contain empty name or color",
        ));
    }

    let tag = state
        .database()
        .with_connection(|conn| {
            queries::update_tag(
                conn,
                tag_id,
                payload.name.as_deref(),
                payload.color.as_deref(),
            )?;
            queries::get_tag_by_id(conn, tag_id)
        })
        .map_err(CommandError::from)?
        .ok_or_else(|| CommandError::new(format!("tag not found: {tag_id}")))?;

    Ok(TagDto::from(tag))
}

#[tauri::command]
pub fn delete_tag(state: State<'_, AppState>, tag_id: i64) -> CommandResult<()> {
    state
        .database()
        .with_connection(|conn| queries::delete_tag(conn, tag_id))
        .map_err(CommandError::from)?;
    Ok(())
}

#[tauri::command]
pub fn add_photo_tag(state: State<'_, AppState>, photo_id: i64, tag_id: i64) -> CommandResult<()> {
    state
        .database()
        .with_connection(|conn| queries::assign_tag(conn, photo_id, tag_id))
        .map_err(CommandError::from)?;
    Ok(())
}

#[tauri::command]
pub fn remove_photo_tag(
    state: State<'_, AppState>,
    photo_id: i64,
    tag_id: i64,
) -> CommandResult<()> {
    state
        .database()
        .with_connection(|conn| queries::remove_tag(conn, photo_id, tag_id))
        .map_err(CommandError::from)?;
    Ok(())
}

#[tauri::command]
pub fn get_settings() -> CommandResult<AppConfig> {
    AppConfig::load_or_default().map_err(CommandError::from)
}

#[tauri::command]
pub fn update_settings(config: AppConfig) -> CommandResult<AppConfig> {
    config.save().map_err(CommandError::from)?;
    Ok(config)
}

#[tauri::command]
pub fn reset_settings() -> CommandResult<AppConfig> {
    AppConfig::reset_to_default().map_err(CommandError::from)
}

#[tauri::command]
pub async fn start_monitoring(state: State<'_, AppState>) -> CommandResult<()> {
    state.start_services().await.map_err(CommandError::from)
}

#[tauri::command]
pub async fn stop_monitoring(state: State<'_, AppState>) -> CommandResult<()> {
    state.stop_services().await.map_err(CommandError::from)
}

#[tauri::command]
pub fn get_monitoring_status(state: State<'_, AppState>) -> CommandResult<MonitoringStatusDto> {
    let status = state.monitoring_status();
    Ok(MonitoringStatusDto::from(status))
}

#[tauri::command]
pub fn get_camera_snapshot(state: State<'_, AppState>) -> CommandResult<CameraSnapshot> {
    Ok(state.osc_listener().latest_snapshot())
}

#[tauri::command]
pub fn get_latest_log_event(state: State<'_, AppState>) -> CommandResult<Option<LogEventDto>> {
    let event = state.log_monitor().latest_event().map(LogEventDto::from);
    Ok(event)
}

impl From<PhotoRecord> for PhotoSummary {
    fn from(record: PhotoRecord) -> Self {
        Self {
            id: record.id,
            filename: record.filename,
            filepath: record.filepath.to_string_lossy().into_owned(),
            taken_at: format_timestamp(record.taken_at),
            normalized: record.normalized,
            ranges: record.ranges,
            computed: record.computed,
            settings: record.settings,
            metadata: FileMetadataDto::from(record.metadata),
            preview_path: record.preview_path,
            thumbnail_path: record.thumbnail_path,
            created_at: format_timestamp(record.created_at),
            updated_at: format_timestamp(record.updated_at),
        }
    }
}

impl From<TagRecord> for TagDto {
    fn from(record: TagRecord) -> Self {
        Self {
            id: record.id,
            name: record.name,
            color: record.color,
            created_at: format_timestamp(record.created_at),
        }
    }
}

impl From<FileMetadata> for FileMetadataDto {
    fn from(metadata: FileMetadata) -> Self {
        Self {
            filesize: metadata.filesize,
            width: metadata.width,
            height: metadata.height,
        }
    }
}

impl From<LogEvent> for LogEventDto {
    fn from(event: LogEvent) -> Self {
        Self {
            log_file: event.log_file.display().to_string(),
            screenshot_path: event.screenshot.local_path.display().to_string(),
            captured_at: format_timestamp(event.screenshot.timestamp_utc),
        }
    }
}

impl From<MonitoringStatus> for MonitoringStatusDto {
    fn from(status: MonitoringStatus) -> Self {
        Self {
            osc_running: status.osc_running,
            osc_local_addr: status.osc_local_addr,
            log_running: status.log_running,
            log_directory: status.log_directory,
        }
    }
}

fn format_timestamp(timestamp: DateTime<Utc>) -> String {
    timestamp.to_rfc3339()
}

#[tauri::command]
pub fn greet(name: &str) -> String {
    format!("Hello, {}! Welcome to Lensy - VRChat Photo Manager 🎉", name)
}

#[tauri::command]
pub async fn generate_thumbnail(photo_path: String) -> CommandResult<String> {
    use std::path::PathBuf;
    use crate::thumbnail::{generate_thumbnail, ThumbnailConfig};

    let path = PathBuf::from(photo_path);
    let config = ThumbnailConfig::default();
    
    let thumbnail_path = generate_thumbnail(&path, &config)
        .await
        .map_err(CommandError::from)?;
    
    Ok(thumbnail_path.display().to_string())
}

#[tauri::command]
pub async fn get_thumbnail_path(photo_path: String) -> CommandResult<Option<String>> {
    use std::path::PathBuf;
    use crate::thumbnail::{thumbnail_exists, ThumbnailConfig};

    let path = PathBuf::from(photo_path);
    let config = ThumbnailConfig::default();
    
    let thumbnail_path = thumbnail_exists(&path, &config)
        .await
        .map_err(CommandError::from)?;
    
    Ok(thumbnail_path.map(|p| p.display().to_string()))
}

#[tauri::command]
pub async fn regenerate_all_thumbnails(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<usize> {
    use std::path::PathBuf;
    use crate::thumbnail::{generate_thumbnail, ThumbnailConfig};
    
    let config = ThumbnailConfig::default();
    
    // Get all photos from database
    let photos = state
        .database()
        .with_connection(|conn| queries::list_recent_photos(conn, 10000))
        .map_err(CommandError::from)?;
    
    let mut count = 0;
    
    for photo in photos {
        let path = PathBuf::from(&photo.filepath);
        
        // Check if file exists
        if !path.exists() {
            continue;
        }
        
        // Generate thumbnail
        match generate_thumbnail(&path, &config).await {
            Ok(thumbnail_path) => {
                // Update database with thumbnail path
                let thumbnail_str = thumbnail_path.display().to_string();
                let result = state.database().with_connection(|conn| {
                    queries::update_photo_thumbnail(conn, photo.id, Some(&thumbnail_str))
                });
                
                if result.is_ok() {
                    count += 1;
                    
                    // Emit event for hot reload
                    #[derive(Clone, serde::Serialize)]
                    struct ThumbnailGenerated {
                        photo_id: i64,
                        thumbnail_path: String,
                    }
                    
                    let _ = app.emit_all("thumbnail-generated", ThumbnailGenerated {
                        photo_id: photo.id,
                        thumbnail_path: thumbnail_str,
                    });
                }
            }
            Err(e) => {
                eprintln!("Failed to generate thumbnail for {}: {}", photo.filepath.display(), e);
            }
        }
    }
    
    Ok(count)
}

/// Result of photo scanning operation.
#[derive(Debug, Serialize)]
pub struct ScanResult {
    pub ingested_count: usize,
}

/// Result of database cleanup operation.
#[derive(Debug, Serialize)]
pub struct CleanupResult {
    pub removed_count: usize,
}

/// Result of thumbnail verification and repair operation.
/// Contains detailed statistics about missing, corrupted, and repaired thumbnails.
#[derive(Debug, Serialize)]
pub struct RepairResult {
    pub missing_preview: usize,
    pub missing_thumbnail: usize,
    pub corrupted_preview: usize,
    pub corrupted_thumbnail: usize,
    pub repaired_preview: usize,
    pub repaired_thumbnail: usize,
}

#[tauri::command]
pub async fn scan_undetected_photos(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<ScanResult> {
    use crate::config::AppConfig;
    use crate::ingest::scan_and_ingest_undetected_photos_with_progress;
    use std::path::PathBuf;

    let config = AppConfig::load_or_default().map_err(CommandError::from)?;
    let photos_path = config.paths.vrchat_photos.replace("%USERPROFILE%", &std::env::var("USERPROFILE").unwrap_or_default());
    let photos_dir = PathBuf::from(&photos_path);

    if !photos_dir.exists() {
        return Err(CommandError::new(format!(
            "VRChat photos directory does not exist: {}",
            photos_dir.display()
        )));
    }

    let app_clone = app.clone();
    let ingested_count = scan_and_ingest_undetected_photos_with_progress(
        state.database(),
        &photos_dir,
        Some(move |progress| {
            let _ = app_clone.emit_all("scan-progress", &progress);
        }),
    )
    .await
    .map_err(CommandError::from)?;

    Ok(ScanResult { ingested_count })
}

#[tauri::command]
pub async fn scan_specific_folder(
    state: State<'_, AppState>,
    app: AppHandle,
    folder_path: String,
) -> CommandResult<ScanResult> {
    use crate::ingest::scan_and_ingest_undetected_photos_with_progress;
    use std::path::PathBuf;

    let folder_dir = PathBuf::from(&folder_path);

    if !folder_dir.exists() {
        return Err(CommandError::new(format!(
            "Specified folder does not exist: {}",
            folder_dir.display()
        )));
    }

    if !folder_dir.is_dir() {
        return Err(CommandError::new(format!(
            "Specified path is not a directory: {}",
            folder_dir.display()
        )));
    }

    let app_clone = app.clone();
    let ingested_count = scan_and_ingest_undetected_photos_with_progress(
        state.database(),
        &folder_dir,
        Some(move |progress| {
            let _ = app_clone.emit_all("scan-progress", &progress);
        }),
    )
    .await
    .map_err(CommandError::from)?;

    Ok(ScanResult { ingested_count })
}

#[tauri::command]
pub async fn cleanup_missing_photos(
    state: State<'_, AppState>,
) -> CommandResult<CleanupResult> {
    use crate::database::queries;

    let all_filepaths = state
        .database()
        .with_connection(|conn| queries::get_all_photo_filepaths(conn))
        .map_err(CommandError::from)?;

    let mut removed_count = 0;

    for filepath in all_filepaths {
        if !filepath.exists() {
            state
                .database()
                .with_connection(|conn| queries::delete_photo_by_filepath(conn, &filepath))
                .map_err(CommandError::from)?;
            removed_count += 1;
        }
    }

    Ok(CleanupResult { removed_count })
}

/// Verifies integrity of all thumbnails and repairs missing or corrupted ones.
/// 
/// This maintenance command scans all photos in the database and checks:
/// - Whether preview and thumbnail files exist on disk
/// - Whether existing thumbnail files are valid images
/// 
/// For any missing or corrupted thumbnails, regenerates them with the appropriate quality level.
/// Uses parallel processing for efficient repair of large photo libraries.
/// 
/// # Returns
/// A `RepairResult` containing detailed statistics about:
/// - Number of missing previews/thumbnails found
/// - Number of corrupted previews/thumbnails found
/// - Number of previews/thumbnails successfully repaired
/// 
/// # Behavior
/// - Scans all photos in the database
/// - Validates both preview and standard thumbnail paths
/// - Regenerates missing or corrupted thumbnails
/// - Emits events for real-time frontend updates during repair
#[tauri::command]
pub async fn verify_and_repair_thumbnails(
    state: State<'_, AppState>,
    app: AppHandle,
) -> CommandResult<RepairResult> {
    use crate::database::queries;
    use crate::thumbnail::{generate_thumbnail_with_quality, ThumbnailConfig, ThumbnailQuality};
    use std::path::PathBuf;
    use futures::stream::{self, StreamExt};

    let config = ThumbnailConfig::default();
    
    // Get all photos from database
    let all_photos = state
        .database()
        .with_connection(|conn| queries::get_all_photos(conn))
        .map_err(CommandError::from)?;

    tracing::info!(total_photos = all_photos.len(), "Starting thumbnail verification");

    let mut missing_preview = 0;
    let mut missing_thumbnail = 0;
    let mut corrupted_preview = 0;
    let mut corrupted_thumbnail = 0;
    let mut repaired_preview = 0;
    let mut repaired_thumbnail = 0;

    // Check each photo's thumbnails
    let photos_to_repair: Vec<_> = all_photos
        .into_iter()
        .filter_map(|photo| {
            let mut needs_preview_repair = false;
            let mut needs_thumbnail_repair = false;

            // Check preview
            if let Some(preview_path) = &photo.preview_path {
                let path = PathBuf::from(preview_path);
                if !path.exists() {
                    missing_preview += 1;
                    needs_preview_repair = true;
                } else if !is_valid_image(&path) {
                    corrupted_preview += 1;
                    needs_preview_repair = true;
                }
            } else {
                missing_preview += 1;
                needs_preview_repair = true;
            }

            // Check thumbnail
            if let Some(thumbnail_path) = &photo.thumbnail_path {
                let path = PathBuf::from(thumbnail_path);
                if !path.exists() {
                    missing_thumbnail += 1;
                    needs_thumbnail_repair = true;
                } else if !is_valid_image(&path) {
                    corrupted_thumbnail += 1;
                    needs_thumbnail_repair = true;
                }
            } else {
                missing_thumbnail += 1;
                needs_thumbnail_repair = true;
            }

            if needs_preview_repair || needs_thumbnail_repair {
                Some((photo, needs_preview_repair, needs_thumbnail_repair))
            } else {
                None
            }
        })
        .collect();

    tracing::info!(
        to_repair = photos_to_repair.len(),
        missing_preview,
        missing_thumbnail,
        corrupted_preview,
        corrupted_thumbnail,
        "Found thumbnails to repair"
    );

    // Repair previews in parallel
    let preview_repairs: Vec<_> = stream::iter(photos_to_repair.iter())
        .filter_map(|(photo, needs_preview, _)| async move {
            if *needs_preview {
                Some((photo.id, photo.filepath.clone()))
            } else {
                None
            }
        })
        .collect()
        .await;

    for (photo_id, filepath) in preview_repairs {
        let filepath = PathBuf::from(&filepath);
        
        match generate_thumbnail_with_quality(&filepath, ThumbnailQuality::Preview, &config.cache_dir).await {
            Ok(preview_path) => {
                let preview_str = preview_path.display().to_string();
                
                let _ = state.database().with_connection(|conn| {
                    queries::update_photo_preview(conn, photo_id, Some(&preview_str))
                });
                
                let _ = app.emit_all("preview-generated", &serde_json::json!({
                    "photo_id": photo_id,
                    "preview_path": preview_str
                }));
                
                repaired_preview += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, photo_id, "Failed to repair preview");
            }
        }
    }

    // Repair thumbnails in parallel
    let thumbnail_repairs: Vec<_> = stream::iter(photos_to_repair.iter())
        .filter_map(|(photo, _, needs_thumbnail)| async move {
            if *needs_thumbnail {
                Some((photo.id, photo.filepath.clone()))
            } else {
                None
            }
        })
        .collect()
        .await;

    for (photo_id, filepath) in thumbnail_repairs {
        let filepath = PathBuf::from(&filepath);
        
        match generate_thumbnail_with_quality(&filepath, ThumbnailQuality::Standard, &config.cache_dir).await {
            Ok(thumbnail_path) => {
                let thumbnail_str = thumbnail_path.display().to_string();
                
                let _ = state.database().with_connection(|conn| {
                    queries::update_photo_thumbnail(conn, photo_id, Some(&thumbnail_str))
                });
                
                let _ = app.emit_all("thumbnail-generated", &serde_json::json!({
                    "photo_id": photo_id,
                    "thumbnail_path": thumbnail_str
                }));
                
                repaired_thumbnail += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, photo_id, "Failed to repair thumbnail");
            }
        }
    }

    tracing::info!(
        repaired_preview,
        repaired_thumbnail,
        "Thumbnail verification and repair completed"
    );

    Ok(RepairResult {
        missing_preview,
        missing_thumbnail,
        corrupted_preview,
        corrupted_thumbnail,
        repaired_preview,
        repaired_thumbnail,
    })
}

/// Validates whether an image file can be read successfully.
/// 
/// Attempts to open and detect the image format. Returns false if the file
/// is corrupted, missing, or not a valid image format.
/// 
/// # Arguments
/// * `path` - Path to the image file to validate
fn is_valid_image(path: &std::path::Path) -> bool {
    use image::io::Reader as ImageReader;
    
    match ImageReader::open(path) {
        Ok(reader) => reader.with_guessed_format().is_ok(),
        Err(_) => false,
    }
}

/// Generates low-quality preview thumbnails for specified photos.
/// 
/// This is the first stage of the 3-stage thumbnail generation system.
/// Previews are 64x64 JPEG images at quality 60, optimized for fast loading.
/// Processes up to 8 thumbnails concurrently for better performance.
/// 
/// Emits `preview-generated` events to the frontend as each preview completes,
/// allowing real-time UI updates.
/// 
/// # Arguments
/// * `photo_ids` - List of photo IDs to generate previews for
/// 
/// # Behavior
/// - Skips photos that already have previews
/// - Processes photos in parallel (buffer_unordered with 8 concurrent tasks)
/// - Updates database with preview paths
/// - Emits events for real-time frontend updates
#[tauri::command]
pub async fn generate_previews(
    state: State<'_, AppState>,
    app: AppHandle,
    photo_ids: Vec<i64>,
) -> CommandResult<()> {
    use crate::thumbnail::{generate_thumbnail_with_quality, ThumbnailConfig, ThumbnailQuality};
    use crate::database::queries;
    use std::path::PathBuf;
    use futures::stream::{self, StreamExt};

    let config = ThumbnailConfig::default();
    
    // Process in parallel (up to 4 concurrent tasks)
    stream::iter(photo_ids)
        .map(|photo_id| {
            let state = state.inner().clone();
            let app = app.clone();
            let cache_dir = config.cache_dir.clone();
            
            async move {
                // Get photo filepath from database
                let photo = match state.database().with_connection(|conn| {
                    queries::get_photo_by_id(conn, photo_id)
                }) {
                    Ok(Some(photo)) => photo,
                    Ok(None) => return, // Photo not found, skip
                    Err(_) => return,
                };

                // Skip if preview already exists
                if photo.preview_path.is_some() {
                    return;
                }

                let filepath = PathBuf::from(&photo.filepath);
                
                // Generate preview thumbnail
                match generate_thumbnail_with_quality(&filepath, ThumbnailQuality::Preview, &cache_dir).await {
                    Ok(preview_path) => {
                        let preview_str = preview_path.display().to_string();
                        
                        // Update database
                        let _ = state.database().with_connection(|conn| {
                            queries::update_photo_preview(conn, photo_id, Some(&preview_str))
                        });
                        
                        // Emit event to frontend
                        let _ = app.emit_all("preview-generated", &serde_json::json!({
                            "photo_id": photo_id,
                            "preview_path": preview_str
                        }));
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, photo_id, "Failed to generate preview");
                    }
                }
            }
        })
        .buffer_unordered(8) // Process up to 8 preview thumbnails concurrently
        .collect::<Vec<_>>()
        .await;

    Ok(())
}

/// Generates high-quality standard thumbnails for specified photos.
/// 
/// This is the second stage of the 3-stage thumbnail generation system.
/// Standard thumbnails are 200x200 JPEG images at quality 85, providing
/// better visual quality for the main photo grid.
/// Processes up to 6 thumbnails concurrently (fewer than previews due to higher processing cost).
/// 
/// Emits `thumbnail-generated` events to the frontend as each thumbnail completes,
/// allowing progressive enhancement of photo display quality.
/// 
/// # Arguments
/// * `photo_ids` - List of photo IDs to generate standard thumbnails for
/// 
/// # Behavior
/// - Skips photos that already have standard thumbnails
/// - Processes photos in parallel (buffer_unordered with 6 concurrent tasks)
/// - Updates database with thumbnail paths
/// - Emits events for real-time frontend updates
#[tauri::command]
pub async fn generate_thumbnails(
    state: State<'_, AppState>,
    app: AppHandle,
    photo_ids: Vec<i64>,
) -> CommandResult<()> {
    use crate::thumbnail::{generate_thumbnail_with_quality, ThumbnailConfig, ThumbnailQuality};
    use crate::database::queries;
    use std::path::PathBuf;
    use futures::stream::{self, StreamExt};

    let config = ThumbnailConfig::default();
    
    // Process in parallel (up to 3 concurrent tasks for standard quality)
    stream::iter(photo_ids)
        .map(|photo_id| {
            let state = state.inner().clone();
            let app = app.clone();
            let cache_dir = config.cache_dir.clone();
            
            async move {
                // Get photo filepath from database
                let photo = match state.database().with_connection(|conn| {
                    queries::get_photo_by_id(conn, photo_id)
                }) {
                    Ok(Some(photo)) => photo,
                    Ok(None) => return,
                    Err(_) => return,
                };

                // Skip if thumbnail already exists
                if photo.thumbnail_path.is_some() {
                    return;
                }

                let filepath = PathBuf::from(&photo.filepath);
                
                // Generate standard thumbnail
                match generate_thumbnail_with_quality(&filepath, ThumbnailQuality::Standard, &cache_dir).await {
                    Ok(thumbnail_path) => {
                        let thumbnail_str = thumbnail_path.display().to_string();
                        
                        // Update database
                        let _ = state.database().with_connection(|conn| {
                            queries::update_photo_thumbnail(conn, photo_id, Some(&thumbnail_str))
                        });
                        
                        // Emit event to frontend
                        let _ = app.emit_all("thumbnail-generated", &serde_json::json!({
                            "photo_id": photo_id,
                            "thumbnail_path": thumbnail_str
                        }));
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, photo_id, "Failed to generate thumbnail");
                    }
                }
            }
        })
        .buffer_unordered(6) // Process up to 6 standard thumbnails concurrently
        .collect::<Vec<_>>()
        .await;

    Ok(())
}

