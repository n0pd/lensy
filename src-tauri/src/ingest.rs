use std::path::Path;

use anyhow::{Context, Result};
use image::ImageFormat;
use tokio::{fs, task};
use tracing::{debug, warn};

use crate::database::queries::{self, PhotoInsert};
use crate::database::Database;
use crate::log_monitor::LogEvent;
use crate::osc::params::CameraSnapshot;
use crate::thumbnail::{generate_thumbnail, ThumbnailConfig};

const EXPECTED_IMAGE_FORMATS: &[ImageFormat] = &[ImageFormat::Png, ImageFormat::Jpeg];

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

    // Generate thumbnail
    let thumbnail_path = if metadata.is_some() {
        match generate_thumbnail(path, &ThumbnailConfig::default()).await {
            Ok(thumb_path) => Some(thumb_path.to_string_lossy().to_string()),
            Err(err) => {
                warn!(error = %err, file = %path.display(), "Failed to generate thumbnail");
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
        thumbnail_path: thumbnail_path.as_deref(),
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
}
