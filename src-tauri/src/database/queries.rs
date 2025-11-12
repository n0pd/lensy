use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{named_params, params, Connection, OptionalExtension, Row};

use crate::osc::params::{
    AfMode, CameraSettings, CameraSnapshot, ComputedParameters, NormalizedParameters,
    RangeParameters, StabilizerMode,
};

/// Column list for SELECT queries on the photos table.
const PHOTO_COLUMN_LIST: &str = "id, filepath, filename, taken_at, \
     zoom_normalized, aperture_normalized, exposure_normalized, distance_normalized, \
     zoom_min, zoom_max, aperture_min, aperture_max, exposure_range, distance_min, distance_max, \
     focal_length, f_number, exposure_compensation, focus_distance, \
     af_mode, af_speed, tracking_speed, focus_lock, stabilizer, position_mode, \
     filesize, width, height, preview_path, thumbnail_path, created_at, updated_at";

/// SQL for inserting or updating a photo record (UPSERT).
/// 
/// Uses ON CONFLICT(filepath) to update existing records while preserving
/// non-NULL values. This allows incremental updates to camera parameters
/// from OSC data without overwriting file metadata.
const UPSERT_PHOTO_SQL: &str = r#"
INSERT INTO photos (
    filepath,
    filename,
    taken_at,
    zoom_normalized,
    aperture_normalized,
    exposure_normalized,
    distance_normalized,
    zoom_min,
    zoom_max,
    aperture_min,
    aperture_max,
    exposure_range,
    distance_min,
    distance_max,
    focal_length,
    f_number,
    exposure_compensation,
    focus_distance,
    af_mode,
    af_speed,
    tracking_speed,
    focus_lock,
    stabilizer,
    position_mode,
    filesize,
    width,
    height,
    preview_path,
    thumbnail_path
) VALUES (
    :filepath,
    :filename,
    :taken_at,
    :zoom_normalized,
    :aperture_normalized,
    :exposure_normalized,
    :distance_normalized,
    :zoom_min,
    :zoom_max,
    :aperture_min,
    :aperture_max,
    :exposure_range,
    :distance_min,
    :distance_max,
    :focal_length,
    :f_number,
    :exposure_compensation,
    :focus_distance,
    :af_mode,
    :af_speed,
    :tracking_speed,
    :focus_lock,
    :stabilizer,
    :position_mode,
    :filesize,
    :width,
    :height,
    :preview_path,
    :thumbnail_path
)
ON CONFLICT(filepath) DO UPDATE SET
    filename = excluded.filename,
    taken_at = excluded.taken_at,
    zoom_normalized = COALESCE(excluded.zoom_normalized, photos.zoom_normalized),
    aperture_normalized = COALESCE(excluded.aperture_normalized, photos.aperture_normalized),
    exposure_normalized = COALESCE(excluded.exposure_normalized, photos.exposure_normalized),
    distance_normalized = COALESCE(excluded.distance_normalized, photos.distance_normalized),
    zoom_min = COALESCE(excluded.zoom_min, photos.zoom_min),
    zoom_max = COALESCE(excluded.zoom_max, photos.zoom_max),
    aperture_min = COALESCE(excluded.aperture_min, photos.aperture_min),
    aperture_max = COALESCE(excluded.aperture_max, photos.aperture_max),
    exposure_range = COALESCE(excluded.exposure_range, photos.exposure_range),
    distance_min = COALESCE(excluded.distance_min, photos.distance_min),
    distance_max = COALESCE(excluded.distance_max, photos.distance_max),
    focal_length = COALESCE(excluded.focal_length, photos.focal_length),
    f_number = COALESCE(excluded.f_number, photos.f_number),
    exposure_compensation = COALESCE(excluded.exposure_compensation, photos.exposure_compensation),
    focus_distance = COALESCE(excluded.focus_distance, photos.focus_distance),
    af_mode = COALESCE(excluded.af_mode, photos.af_mode),
    af_speed = COALESCE(excluded.af_speed, photos.af_speed),
    tracking_speed = COALESCE(excluded.tracking_speed, photos.tracking_speed),
    focus_lock = COALESCE(excluded.focus_lock, photos.focus_lock),
    stabilizer = COALESCE(excluded.stabilizer, photos.stabilizer),
    position_mode = COALESCE(excluded.position_mode, photos.position_mode),
    filesize = COALESCE(excluded.filesize, photos.filesize),
    width = COALESCE(excluded.width, photos.width),
    height = COALESCE(excluded.height, photos.height),
    preview_path = COALESCE(excluded.preview_path, photos.preview_path),
    thumbnail_path = COALESCE(excluded.thumbnail_path, photos.thumbnail_path),
    updated_at = CURRENT_TIMESTAMP;
"#;

/// Data transfer object for inserting photos into the database.
#[derive(Clone, Debug)]
pub struct PhotoInsert<'a> {
    pub filepath: &'a Path,
    pub filename: &'a str,
    pub taken_at: DateTime<Utc>,
    pub snapshot: &'a CameraSnapshot,
    pub filesize: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub preview_path: Option<&'a str>,
    pub thumbnail_path: Option<&'a str>,
}

/// Complete photo record retrieved from the database.
#[derive(Clone, Debug)]
pub struct PhotoRecord {
    pub id: i64,
    pub filepath: PathBuf,
    pub filename: String,
    pub taken_at: DateTime<Utc>,
    pub normalized: NormalizedParameters,
    pub ranges: RangeParameters,
    pub computed: ComputedParameters,
    pub settings: CameraSettings,
    pub metadata: FileMetadata,
    pub preview_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// File metadata stored in the database.
#[derive(Clone, Debug, Default)]
pub struct FileMetadata {
    pub filesize: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

/// Tag record from the database.
#[derive(Clone, Debug)]
pub struct TagRecord {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: DateTime<Utc>,
}

/// Inserts or updates a photo record in the database.
/// 
/// Uses UPSERT semantics (INSERT ... ON CONFLICT DO UPDATE) to handle
/// both new photos and updates to existing records. The filepath is the
/// unique key for conflict resolution.
/// 
/// When updating an existing record, preserves existing non-NULL values
/// using COALESCE, allowing incremental updates from different sources
/// (e.g., log events vs. manual scans).
/// 
/// # Arguments
/// * `conn` - Database connection
/// * `photo` - Photo data to insert/update
/// 
/// # Returns
/// The database ID of the inserted or updated photo record.
pub fn upsert_photo(conn: &Connection, photo: &PhotoInsert<'_>) -> Result<i64> {
    let filepath = photo.filepath.to_string_lossy().into_owned();

    let filesize = match photo.filesize {
        Some(value) => Some(
            i64::try_from(value)
                .with_context(|| format!("filesize {value} exceeds SQLite INTEGER range"))?,
        ),
        None => None,
    };
    let width = photo.width.map(|value| i64::from(value));
    let height = photo.height.map(|value| i64::from(value));
    let focus_lock = photo
        .snapshot
        .settings
        .focus_lock
        .map(|value| if value { 1_i64 } else { 0_i64 });
    let af_mode = photo.snapshot.settings.af_mode.as_ref().map(af_mode_to_str);
    let stabilizer = photo
        .snapshot
        .settings
        .stabilizer
        .as_ref()
        .map(stabilizer_mode_to_str);

    conn.execute(
        UPSERT_PHOTO_SQL,
        named_params! {
            ":filepath": filepath.as_str(),
            ":filename": photo.filename,
            ":taken_at": photo.taken_at,
            ":zoom_normalized": as_f64(photo.snapshot.normalized.zoom),
            ":aperture_normalized": as_f64(photo.snapshot.normalized.aperture),
            ":exposure_normalized": as_f64(photo.snapshot.normalized.exposure),
            ":distance_normalized": as_f64(photo.snapshot.normalized.distance),
            ":zoom_min": as_f64(photo.snapshot.ranges.zoom_min),
            ":zoom_max": as_f64(photo.snapshot.ranges.zoom_max),
            ":aperture_min": as_f64(photo.snapshot.ranges.aperture_min),
            ":aperture_max": as_f64(photo.snapshot.ranges.aperture_max),
            ":exposure_range": as_f64(photo.snapshot.ranges.exposure_range),
            ":distance_min": as_f64(photo.snapshot.ranges.distance_min),
            ":distance_max": as_f64(photo.snapshot.ranges.distance_max),
            ":focal_length": as_f64(photo.snapshot.computed.focal_length_mm),
            ":f_number": as_f64(photo.snapshot.computed.f_number),
            ":exposure_compensation": as_f64(photo.snapshot.computed.exposure_compensation_ev),
            ":focus_distance": as_f64(photo.snapshot.computed.focus_distance_m),
            ":af_mode": af_mode,
            ":af_speed": photo.snapshot.settings.af_speed.as_deref(),
            ":tracking_speed": photo.snapshot.settings.tracking_speed.as_deref(),
            ":focus_lock": focus_lock,
            ":stabilizer": stabilizer,
            ":position_mode": photo.snapshot.settings.position_mode.as_deref(),
            ":filesize": filesize,
            ":width": width,
            ":height": height,
            ":preview_path": photo.preview_path,
            ":thumbnail_path": photo.thumbnail_path,
        },
    )?;

    let id: i64 = conn.query_row(
        "SELECT id FROM photos WHERE filepath = ?1",
        params![filepath],
        |row| row.get(0),
    )?;
    Ok(id)
}

/// Retrieves a photo record by its database ID.
/// 
/// # Returns
/// - `Some(PhotoRecord)` if the photo exists
/// - `None` if no photo with the given ID exists
pub fn get_photo_by_id(conn: &Connection, id: i64) -> Result<Option<PhotoRecord>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM photos WHERE id = ?1",
        PHOTO_COLUMN_LIST
    ))?;
    let result = stmt.query_row([id], map_photo_row).optional()?;
    Ok(result)
}

/// Retrieves a photo record by its file path.
/// 
/// # Returns
/// - `Some(PhotoRecord)` if the photo exists
/// - `None` if no photo with the given path exists
pub fn get_photo_by_path(conn: &Connection, path: &Path) -> Result<Option<PhotoRecord>> {
    let path_str = path.to_string_lossy();
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM photos WHERE filepath = ?1",
        PHOTO_COLUMN_LIST
    ))?;
    let result = stmt
        .query_row([path_str.as_ref()], map_photo_row)
        .optional()?;
    Ok(result)
}

/// Retrieves the most recent photos, ordered by taken_at descending.
/// 
/// This is a convenience wrapper around `list_recent_photos_paginated`
/// with offset=0.
pub fn list_recent_photos(conn: &Connection, limit: usize) -> Result<Vec<PhotoRecord>> {
    list_recent_photos_paginated(conn, limit, 0)
}

pub fn list_recent_photos_paginated(conn: &Connection, limit: usize, offset: usize) -> Result<Vec<PhotoRecord>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM photos ORDER BY taken_at DESC LIMIT ?1 OFFSET ?2",
        PHOTO_COLUMN_LIST
    ))?;
    let mut rows = stmt.query([limit as i64, offset as i64])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(map_photo_row(row)?);
    }
    Ok(records)
}

pub fn count_photos(conn: &Connection) -> Result<i64> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM photos", [], |row| row.get(0))?;
    Ok(count)
}

/// Retrieves all photos from the database, ordered by taken_at descending.
/// 
/// This function is primarily used for maintenance operations like thumbnail
/// verification and repair, where all photos need to be checked.
/// 
/// # Warning
/// This loads all photos into memory. For large libraries, use paginated
/// queries like `list_recent_photos_paginated` instead.
pub fn get_all_photos(conn: &Connection) -> Result<Vec<PhotoRecord>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM photos ORDER BY taken_at DESC",
        PHOTO_COLUMN_LIST
    ))?;
    let mut rows = stmt.query([])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(map_photo_row(row)?);
    }
    Ok(records)
}

#[derive(Clone, Debug)]
pub struct PhotoStats {
    pub total_count: i64,
    pub total_size: i64,
    pub recent_count: i64,
    pub thumbnail_count: i64,
}

pub fn get_photo_stats(conn: &Connection) -> Result<PhotoStats> {
    let total_count: i64 = conn.query_row("SELECT COUNT(*) FROM photos", [], |row| row.get(0))?;
    
    let total_size: i64 = conn.query_row(
        "SELECT COALESCE(SUM(filesize), 0) FROM photos WHERE filesize IS NOT NULL",
        [],
        |row| row.get(0),
    )?;
    
    // 7日以内の写真数
    let recent_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE taken_at >= datetime('now', '-7 days')",
        [],
        |row| row.get(0),
    )?;
    
    let thumbnail_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE thumbnail_path IS NOT NULL",
        [],
        |row| row.get(0),
    )?;
    
    Ok(PhotoStats {
        total_count,
        total_size,
        recent_count,
        thumbnail_count,
    })
}

pub fn upsert_tag(conn: &Connection, name: &str, color: Option<&str>) -> Result<i64> {
    conn.execute(
        "INSERT INTO tags (name, color) VALUES (?1, COALESCE(?2, '#3B82F6')) ON CONFLICT(name) DO UPDATE SET color = COALESCE(excluded.color, tags.color)",
        params![name, color],
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM tags WHERE name = ?1",
        params![name],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn list_tags(conn: &Connection) -> Result<Vec<TagRecord>> {
    let mut stmt =
        conn.prepare("SELECT id, name, color, created_at FROM tags ORDER BY name ASC")?;
    let mut rows = stmt.query([])?;
    let mut tags = Vec::new();
    while let Some(row) = rows.next()? {
        tags.push(TagRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            created_at: row.get(3)?,
        });
    }
    Ok(tags)
}

pub fn get_tag_by_id(conn: &Connection, tag_id: i64) -> Result<Option<TagRecord>> {
    let mut stmt = conn.prepare("SELECT id, name, color, created_at FROM tags WHERE id = ?1")?;
    let record = stmt
        .query_row([tag_id], |row| {
            Ok(TagRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                created_at: row.get(3)?,
            })
        })
        .optional()?;
    Ok(record)
}

pub fn update_tag(
    conn: &Connection,
    tag_id: i64,
    name: Option<&str>,
    color: Option<&str>,
) -> Result<()> {
    ensure!(name.is_some() || color.is_some(), "no updates supplied");

    conn.execute(
        "UPDATE tags SET name = COALESCE(?2, name), color = COALESCE(?3, color) WHERE id = ?1",
        params![tag_id, name, color],
    )?;

    ensure!(conn.changes() > 0, "tag with id {} does not exist", tag_id);

    Ok(())
}

/// Updates the standard quality thumbnail path for a photo.
/// 
/// This function is called after a standard thumbnail (200x200, quality 85)
/// has been generated to update the database record.
/// 
/// # Arguments
/// * `conn` - Database connection
/// * `photo_id` - ID of the photo to update
/// * `thumbnail_path` - Path to the generated thumbnail, or None to clear
/// 
/// # Errors
/// Returns an error if the photo ID doesn't exist.
pub fn update_photo_thumbnail(
    conn: &Connection,
    photo_id: i64,
    thumbnail_path: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE photos SET thumbnail_path = ?2 WHERE id = ?1",
        params![photo_id, thumbnail_path],
    )?;

    ensure!(conn.changes() > 0, "photo with id {} does not exist", photo_id);

    Ok(())
}

/// Updates the preview quality thumbnail path for a photo.
/// 
/// This function is called after a preview thumbnail (64x64, quality 60)
/// has been generated to update the database record.
/// 
/// # Arguments
/// * `conn` - Database connection
/// * `photo_id` - ID of the photo to update
/// * `preview_path` - Path to the generated preview, or None to clear
/// 
/// # Errors
/// Returns an error if the photo ID doesn't exist.
pub fn update_photo_preview(
    conn: &Connection,
    photo_id: i64,
    preview_path: Option<&str>,
) -> Result<()> {
    conn.execute(
        "UPDATE photos SET preview_path = ?2 WHERE id = ?1",
        params![photo_id, preview_path],
    )?;

    ensure!(conn.changes() > 0, "photo with id {} does not exist", photo_id);

    Ok(())
}

pub fn delete_tag(conn: &Connection, tag_id: i64) -> Result<()> {
    conn.execute("DELETE FROM tags WHERE id = ?1", params![tag_id])?;
    ensure!(conn.changes() > 0, "tag with id {} does not exist", tag_id);
    Ok(())
}

pub fn assign_tag(conn: &Connection, photo_id: i64, tag_id: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO photo_tags (photo_id, tag_id) VALUES (?1, ?2)",
        params![photo_id, tag_id],
    )?;
    Ok(())
}

pub fn remove_tag(conn: &Connection, photo_id: i64, tag_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM photo_tags WHERE photo_id = ?1 AND tag_id = ?2",
        params![photo_id, tag_id],
    )?;
    Ok(())
}

pub fn tags_for_photo(conn: &Connection, photo_id: i64) -> Result<Vec<TagRecord>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.name, t.color, t.created_at FROM tags t INNER JOIN photo_tags pt ON t.id = pt.tag_id WHERE pt.photo_id = ?1 ORDER BY t.name",
    )?;
    let mut rows = stmt.query([photo_id])?;
    let mut tags = Vec::new();
    while let Some(row) = rows.next()? {
        tags.push(TagRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            created_at: row.get(3)?,
        });
    }
    Ok(tags)
}

fn map_photo_row(row: &Row<'_>) -> rusqlite::Result<PhotoRecord> {
    let filepath: String = row.get("filepath")?;
    let normalized = NormalizedParameters {
        zoom: get_f32(row, "zoom_normalized")?,
        aperture: get_f32(row, "aperture_normalized")?,
        exposure: get_f32(row, "exposure_normalized")?,
        distance: get_f32(row, "distance_normalized")?,
    };
    let ranges = RangeParameters {
        zoom_min: get_f32(row, "zoom_min")?,
        zoom_max: get_f32(row, "zoom_max")?,
        aperture_min: get_f32(row, "aperture_min")?,
        aperture_max: get_f32(row, "aperture_max")?,
        exposure_range: get_f32(row, "exposure_range")?,
        distance_min: get_f32(row, "distance_min")?,
        distance_max: get_f32(row, "distance_max")?,
    };
    let computed = ComputedParameters {
        focal_length_mm: get_f32(row, "focal_length")?,
        f_number: get_f32(row, "f_number")?,
        exposure_compensation_ev: get_f32(row, "exposure_compensation")?,
        focus_distance_m: get_f32(row, "focus_distance")?,
    };

    let settings = CameraSettings {
        af_mode: row
            .get::<_, Option<String>>("af_mode")?
            .as_deref()
            .and_then(parse_af_mode),
        stabilizer: row
            .get::<_, Option<String>>("stabilizer")?
            .as_deref()
            .and_then(parse_stabilizer_mode),
        focus_lock: row
            .get::<_, Option<i64>>("focus_lock")?
            .map(|value| value != 0),
        af_speed: row.get("af_speed")?,
        tracking_speed: row.get("tracking_speed")?,
        position_mode: row.get("position_mode")?,
    };

    let metadata = FileMetadata {
        filesize: row.get("filesize")?,
        width: row.get("width")?,
        height: row.get("height")?,
    };

    Ok(PhotoRecord {
        id: row.get("id")?,
        filepath: PathBuf::from(filepath),
        filename: row.get("filename")?,
        taken_at: row.get("taken_at")?,
        normalized,
        ranges,
        computed,
        settings,
        metadata,
        preview_path: row.get("preview_path")?,
        thumbnail_path: row.get("thumbnail_path")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn get_f32(row: &Row<'_>, column: &str) -> rusqlite::Result<Option<f32>> {
    Ok(row.get::<_, Option<f64>>(column)?.map(|value| value as f32))
}

fn as_f64(value: Option<f32>) -> Option<f64> {
    value.map(|v| v as f64)
}

fn af_mode_to_str(mode: &AfMode) -> &str {
    match mode {
        AfMode::Auto => "Auto",
        AfMode::Manual => "Manual",
    }
}

fn stabilizer_mode_to_str(mode: &StabilizerMode) -> &str {
    match mode {
        StabilizerMode::Off => "Off",
        StabilizerMode::On => "On",
        StabilizerMode::Auto => "Auto",
    }
}

fn parse_af_mode(value: &str) -> Option<AfMode> {
    match value.to_ascii_lowercase().as_str() {
        "auto" => Some(AfMode::Auto),
        "manual" => Some(AfMode::Manual),
        _ => None,
    }
}

fn parse_stabilizer_mode(value: &str) -> Option<StabilizerMode> {
    match value.to_ascii_lowercase().as_str() {
        "off" => Some(StabilizerMode::Off),
        "on" => Some(StabilizerMode::On),
        "auto" => Some(StabilizerMode::Auto),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::schema;
    use chrono::{TimeZone, Utc};
    use std::path::Path;

    fn setup_connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        schema::enable_pragmas(&conn).unwrap();
        schema::apply_migrations(&conn).unwrap();
        conn
    }

    fn sample_snapshot() -> CameraSnapshot {
        let mut snapshot = CameraSnapshot::default();
        snapshot.normalized.zoom = Some(0.5);
        snapshot.ranges.zoom_min = Some(10.0);
        snapshot.ranges.zoom_max = Some(100.0);
        snapshot.computed.focal_length_mm = Some(55.0);
        snapshot
    }

    #[test]
    fn inserts_and_fetches_photo() {
        let conn = setup_connection();
        let snapshot = sample_snapshot();
        let photo = PhotoInsert {
            filepath: Path::new("C:/Photos/VRChat/test.png"),
            filename: "test.png",
            taken_at: Utc.with_ymd_and_hms(2025, 1, 2, 3, 4, 5).single().unwrap(),
            snapshot: &snapshot,
            filesize: Some(4096),
            width: Some(1920),
            height: Some(1080),
            thumbnail_path: None,
        };

        let id = upsert_photo(&conn, &photo).expect("insert");
        let fetched = get_photo_by_id(&conn, id).expect("fetch").expect("record");
        assert_eq!(fetched.filename, "test.png");
        assert_eq!(fetched.normalized.zoom, Some(0.5));
        assert_eq!(fetched.metadata.filesize, Some(4096));
    }

    #[test]
    fn upserts_and_lists_tags() {
        let conn = setup_connection();
        let snapshot = sample_snapshot();
        let photo = PhotoInsert {
            filepath: Path::new("C:/Photos/VRChat/sample.png"),
            filename: "sample.png",
            taken_at: Utc.with_ymd_and_hms(2025, 1, 2, 3, 4, 5).single().unwrap(),
            snapshot: &snapshot,
            filesize: None,
            width: None,
            height: None,
            thumbnail_path: None,
        };
        let photo_id = upsert_photo(&conn, &photo).unwrap();
        let tag_id = upsert_tag(&conn, "Portrait", Some("#FF0000")).unwrap();
        let tags = list_tags(&conn).unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].id, tag_id);
        assign_tag(&conn, photo_id, tag_id).unwrap();
        let linked = tags_for_photo(&conn, photo_id).unwrap();
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].id, tag_id);
        remove_tag(&conn, photo_id, tag_id).unwrap();
        assert!(tags_for_photo(&conn, photo_id).unwrap().is_empty());
    }

    #[test]
    fn updates_and_deletes_tag_records() {
        let conn = setup_connection();
        let tag_id = upsert_tag(&conn, "Portrait", None).unwrap();

        update_tag(&conn, tag_id, Some("Landscape"), Some("#00FF00")).unwrap();
        let updated = get_tag_by_id(&conn, tag_id)
            .unwrap()
            .expect("tag should exist");
        assert_eq!(updated.name, "Landscape");
        assert_eq!(updated.color, "#00FF00");

        delete_tag(&conn, tag_id).unwrap();
        assert!(get_tag_by_id(&conn, tag_id).unwrap().is_none());
    }
}

/// Returns a set of all filepaths currently stored in the photos table
pub fn get_all_photo_filepaths(conn: &Connection) -> Result<std::collections::HashSet<PathBuf>> {
    let mut stmt = conn.prepare("SELECT filepath FROM photos")?;
    let rows = stmt.query_map([], |row| {
        let filepath: String = row.get(0)?;
        Ok(PathBuf::from(filepath))
    })?;
    
    let mut paths = std::collections::HashSet::new();
    for row in rows {
        paths.insert(row?);
    }
    Ok(paths)
}

/// Deletes a photo record by filepath
pub fn delete_photo_by_filepath(conn: &Connection, filepath: &Path) -> Result<()> {
    let filepath_str = filepath.to_string_lossy();
    conn.execute("DELETE FROM photos WHERE filepath = ?1", [filepath_str.as_ref()])?;
    Ok(())
}

