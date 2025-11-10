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

#[derive(Clone)]
pub struct AppState {
    inner: Arc<AppStateInner>,
}

struct AppStateInner {
    database: Database,
    osc_listener: Arc<OscListener>,
    log_monitor: Arc<LogMonitor>,
    photo_ingest_task: Mutex<Option<JoinHandle<()>>>,
}

impl AppState {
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

    pub fn database(&self) -> &Database {
        &self.inner.database
    }

    pub fn osc_listener(&self) -> Arc<OscListener> {
        Arc::clone(&self.inner.osc_listener)
    }

    pub fn log_monitor(&self) -> Arc<LogMonitor> {
        Arc::clone(&self.inner.log_monitor)
    }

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

#[derive(Clone, Debug, Serialize)]
pub struct MonitoringStatus {
    pub osc_running: bool,
    pub osc_local_addr: Option<String>,
    pub log_running: bool,
    pub log_directory: String,
}
