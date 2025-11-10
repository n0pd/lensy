use std::sync::Arc;

use anyhow::{Context, Result};
use tracing::{debug, info};

use crate::database::Database;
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

        Ok(())
    }

    pub async fn stop_services(&self) -> Result<()> {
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
}
