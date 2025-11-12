use std::sync::Arc;

use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use tokio::{sync::broadcast::error::RecvError, task::JoinHandle};
use tracing::{debug, error, info, warn};

use crate::database::Database;
use crate::ingest;
use crate::log_monitor::{LogMonitor, LogMonitorConfig, LogMonitorError};
use crate::osc::{OscListener, OscListenerConfig, OscListenerError};

/// Central application state managing all background services.
/// 
/// This struct coordinates the lifecycle of:
/// - Database connection pool
/// - OSC listener (UDP server for camera parameters)
/// - Log monitor (file watcher for VRChat logs)
/// - Photo ingest task (correlates log events with OSC data)
#[derive(Clone)]
pub struct AppState {
    inner: Arc<AppStateInner>,
}

/// Inner state wrapped in Arc for thread-safe sharing.
struct AppStateInner {
    database: Database,
    osc_listener: Arc<OscListener>,
    log_monitor: Arc<LogMonitor>,
    photo_ingest_task: Mutex<Option<JoinHandle<()>>>,
}

impl AppState {
    /// Initializes the application state with default configuration.
    /// 
    /// Creates:
    /// - SQLite database connection pool
    /// - OSC listener (not started)
    /// - Log monitor (not started)
    /// 
    /// # Errors
    /// Returns an error if the database cannot be opened or initialized.
    pub fn initialize() -> Result<Self> {
        let database = Database::open_default().context("failed to open application database")?;
        let osc_listener = Arc::new(OscListener::new(OscListenerConfig::default()));
        let log_monitor = Arc::new(LogMonitor::new(LogMonitorConfig::default()));

        Ok(Self {
            inner: Arc::new(AppStateInner {
                database,
                osc_listener,
                log_monitor,
                photo_ingest_task: Mutex::new(None),
            }),
        })
    }

    /// Returns a reference to the database connection pool.
    pub fn database(&self) -> &Database {
        &self.inner.database
    }

    /// Returns a cloned Arc to the OSC listener.
    pub fn osc_listener(&self) -> Arc<OscListener> {
        Arc::clone(&self.inner.osc_listener)
    }

    /// Returns a cloned Arc to the log monitor.
    pub fn log_monitor(&self) -> Arc<LogMonitor> {
        Arc::clone(&self.inner.log_monitor)
    }

    /// Returns the current status of all monitoring services.
    pub fn monitoring_status(&self) -> MonitoringStatus {
        let osc_listener = &self.inner.osc_listener;
        let log_monitor = &self.inner.log_monitor;

        MonitoringStatus {
            osc_running: osc_listener.is_running(),
            osc_local_addr: osc_listener.local_addr().map(|addr| addr.to_string()),
            log_running: log_monitor.is_running(),
            log_directory: log_monitor.directory().display().to_string(),
        }
    }

    /// Starts all background services (OSC listener, log monitor, ingest task).
    /// 
    /// Safe to call multiple times - already-running services are not restarted.
    /// 
    /// # Behavior
    /// 1. Starts OSC listener (UDP server on port 9001)
    /// 2. Starts log monitor (file watcher for VRChat logs)
    /// 3. Starts photo ingest task (correlates log events with OSC snapshots)
    /// 
    /// # Errors
    /// Returns an error if either service fails to start (except AlreadyRunning).
    pub async fn start_services(&self) -> Result<()> {
        match self.inner.osc_listener.start().await {
            Ok(()) => info!("OSC listener started"),
            Err(OscListenerError::AlreadyRunning) => {
                debug!("OSC listener already running")
            }
            Err(err) => return Err(err).context("failed to start OSC listener"),
        }

        match self.inner.log_monitor.start().await {
            Ok(()) => info!("Log monitor started"),
            Err(LogMonitorError::AlreadyRunning) => debug!("Log monitor already running"),
            Err(err) => return Err(err).context("failed to start log monitor"),
        }

        self.ensure_photo_ingest_task();

        Ok(())
    }

    /// Stops all background services gracefully.
    /// 
    /// Aborts the photo ingest task and stops both the log monitor and OSC listener.
    /// Waits for services to shut down cleanly.
    /// 
    /// # Errors
    /// Returns an error if either the log monitor or OSC listener fails to stop.
    pub async fn stop_services(&self) -> Result<()> {
        let ingest_handle = { self.inner.photo_ingest_task.lock().take() };
        if let Some(handle) = ingest_handle {
            handle.abort();
            if let Err(err) = handle.await {
                debug!(error = %err, "Photo ingest task terminated with error");
            }
        }

        self.inner
            .log_monitor
            .stop()
            .await
            .context("failed to stop log monitor")?;
        self.inner
            .osc_listener
            .stop()
            .await
            .context("failed to stop OSC listener")?;
        info!("Background services stopped");
        Ok(())
    }

    /// Ensures the photo ingest background task is running.
    /// 
    /// Creates a task that:
    /// 1. Subscribes to log events from the log monitor
    /// 2. Retrieves camera snapshots from the OSC listener
    /// 3. Correlates events with snapshots
    /// 4. Ingests photos into the database
    /// 
    /// Safe to call multiple times - does nothing if task is already running.
    fn ensure_photo_ingest_task(&self) {
        let mut guard = self.inner.photo_ingest_task.lock();
        if guard.is_some() {
            return;
        }

        let mut receiver = self.inner.log_monitor.subscribe();
        let state = self.clone();

        let handle = tokio::spawn(async move {
            loop {
                match receiver.recv().await {
                    Ok(event) => {
                        let snapshot = state.osc_listener().latest_snapshot();
                        if let Err(err) =
                            ingest::ingest_log_event(state.database(), &event, &snapshot).await
                        {
                            error!(
                                error = %err,
                                file = %event.screenshot.local_path.display(),
                                "Failed to ingest screenshot"
                            );
                        } else {
                            debug!(file = %event.screenshot.local_path.display(), "Ingested screenshot" );
                        }
                    }
                    Err(RecvError::Closed) => {
                        debug!("Photo ingest receiver closed");
                        break;
                    }
                    Err(RecvError::Lagged(skipped)) => {
                        warn!(skipped, "Photo ingest receiver lagged; skipping events");
                    }
                }
            }
        });

        *guard = Some(handle);
    }
}

/// Status information for all monitoring services.
#[derive(Clone, Debug, Serialize)]
pub struct MonitoringStatus {
    pub osc_running: bool,
    pub osc_local_addr: Option<String>,
    pub log_running: bool,
    pub log_directory: String,
}
