use anyhow::anyhow;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::config::AppConfig;
use crate::database::queries;
use crate::database::queries::{FileMetadata, PhotoRecord, TagRecord};
use crate::log_monitor::LogEvent;
use crate::osc::params::{
    CameraSettings, CameraSnapshot, ComputedParameters, NormalizedParameters, RangeParameters,
};
use crate::state::{AppState, MonitoringStatus};

const DEFAULT_PHOTO_LIMIT: usize = 50;

pub type CommandResult<T> = std::result::Result<T, CommandError>;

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
    pub thumbnail_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct PhotoDetail {
    pub photo: PhotoSummary,
    pub tags: Vec<TagDto>,
}

#[derive(Debug, Serialize)]
pub struct TagDto {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct FileMetadataDto {
    pub filesize: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct LogEventDto {
    pub log_file: String,
    pub screenshot_path: String,
    pub captured_at: String,
}

#[derive(Debug, Serialize)]
pub struct MonitoringStatusDto {
    pub osc_running: bool,
    pub osc_local_addr: Option<String>,
    pub log_running: bool,
    pub log_directory: String,
}

#[tauri::command]
pub fn get_photos(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> CommandResult<Vec<PhotoSummary>> {
    use std::path::Path;
    
    let limit = limit.unwrap_or(DEFAULT_PHOTO_LIMIT);
    let records = state
        .database()
        .with_connection(|conn| queries::list_recent_photos(conn, limit))
        .map_err(CommandError::from)?;

    // Filter out photos whose files don't exist
    let existing_photos: Vec<PhotoSummary> = records
        .into_iter()
        .filter(|record| {
            let path = Path::new(&record.filepath);
            path.exists()
        })
        .map(PhotoSummary::from)
        .collect();

    Ok(existing_photos)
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
pub async fn regenerate_all_thumbnails(state: State<'_, AppState>) -> CommandResult<usize> {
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
                }
            }
            Err(e) => {
                eprintln!("Failed to generate thumbnail for {}: {}", photo.filepath.display(), e);
            }
        }
    }
    
    Ok(count)
}
