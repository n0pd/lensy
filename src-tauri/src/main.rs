#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use std::sync::OnceLock;

use anyhow::Result;
use lensy_backend::{commands, config::AppConfig, ingest::scan_and_ingest_undetected_photos, state::AppState};
use std::path::PathBuf;
use tauri::Manager;
use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

fn main() {
    init_tracing();

    if let Err(err) = run() {
        error!(error = ?err, "Application terminated with error");
        eprintln!("lensy backend failed: {err:?}");
    }
}

fn run() -> Result<()> {
    let state = AppState::initialize()?;

    tauri::Builder::default()
        .manage(state.clone())
        .setup(|app| {
            let app_handle = app.handle();
            let startup_state = app_handle.state::<AppState>().inner().clone();
            tauri::async_runtime::spawn(async move {
                // Start background services
                if let Err(err) = startup_state.start_services().await {
                    error!(error = ?err, "Failed to start background services");
                } else {
                    info!("Background services started");
                }

                // Scan for undetected photos on startup
                if let Err(err) = scan_undetected_photos_on_startup(&startup_state).await {
                    error!(error = ?err, "Failed to scan for undetected photos on startup");
                }
            });

            let shutdown_handle = app_handle.clone();
            app.listen_global("tauri://close-requested", move |_| {
                let state = shutdown_handle.state::<AppState>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = state.stop_services().await {
                        error!(error = ?err, "Failed to stop background services");
                    }
                });
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::greet,
            commands::get_photos,
            commands::get_photos_count,
            commands::get_photo_stats,
            commands::get_photo_detail,
            commands::get_tags,
            commands::create_tag,
            commands::update_tag,
            commands::delete_tag,
            commands::add_photo_tag,
            commands::remove_photo_tag,
            commands::get_settings,
            commands::update_settings,
            commands::reset_settings,
            commands::start_monitoring,
            commands::stop_monitoring,
            commands::get_monitoring_status,
            commands::get_camera_snapshot,
            commands::get_latest_log_event,
            commands::generate_thumbnail,
            commands::get_thumbnail_path,
            commands::regenerate_all_thumbnails,
            commands::scan_undetected_photos,
            commands::scan_specific_folder,
            commands::cleanup_missing_photos,
            commands::verify_and_repair_thumbnails,
            commands::generate_previews,
            commands::generate_thumbnails
        ])
        .run(tauri::generate_context!())?;

    Ok(())
}

fn init_tracing() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let env_filter = EnvFilter::try_from_default_env()
            .or_else(|_| EnvFilter::try_new("info"))
            .expect("valid default env filter");

        fmt()
            .with_env_filter(env_filter)
            .with_target(true)
            .compact()
            .init();
    });
}

async fn scan_undetected_photos_on_startup(state: &AppState) -> Result<()> {
    let mut config = AppConfig::load_or_default()?;
    
    // Skip if initial scan is already completed and scan_on_startup is false
    if config.monitoring.initial_scan_completed && !config.monitoring.scan_on_startup {
        info!("Startup scan skipped (already completed and scan_on_startup is disabled)");
        return Ok(());
    }

    info!("Scanning for undetected photos on startup");

    let photos_path = config.paths.vrchat_photos.replace("%USERPROFILE%", &std::env::var("USERPROFILE").unwrap_or_default());
    let photos_dir = PathBuf::from(&photos_path);

    if !photos_dir.exists() {
        info!(
            directory = %photos_dir.display(),
            "VRChat photos directory does not exist, skipping scan"
        );
        return Ok(());
    }

    let ingested_count = scan_and_ingest_undetected_photos(state.database(), &photos_dir).await?;
    info!(
        count = ingested_count,
        "Startup scan completed"
    );

    // Mark initial scan as completed
    if !config.monitoring.initial_scan_completed {
        config.monitoring.initial_scan_completed = true;
        if let Err(err) = config.save() {
            error!(error = ?err, "Failed to save config after initial scan");
        } else {
            info!("Initial scan marked as completed");
        }
    }

    Ok(())
}

