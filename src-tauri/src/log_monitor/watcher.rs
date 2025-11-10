use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use tokio::fs;
use tokio::io::{AsyncBufReadExt, AsyncSeekExt, BufReader};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{interval, MissedTickBehavior};
use tracing::{debug, error, info, warn};

use super::parser::{ScreenshotEvent, ScreenshotParser};

/// Log monitor configuration describing where VRChat logs live.
#[derive(Clone, Debug)]
pub struct LogMonitorConfig {
    pub directory: PathBuf,
    pub filename_prefix: String,
    pub file_extension: String,
    pub poll_interval: Duration,
}

impl Default for LogMonitorConfig {
    fn default() -> Self {
        // %LOCALAPPDATA% points to C:\Users\{user}\AppData\Local
        // VRChat logs are in LocalLow, so we need to go up one level and into LocalLow
        let directory = std::env::var("LOCALAPPDATA")
            .map(|base| {
                PathBuf::from(base)
                    .parent()
                    .expect("LOCALAPPDATA should have a parent")
                    .join("LocalLow")
                    .join("VRChat")
                    .join("VRChat")
            })
            .unwrap_or_else(|_| PathBuf::from("."));

        Self {
            directory,
            filename_prefix: "output_log_".to_string(),
            file_extension: ".txt".to_string(),
            poll_interval: Duration::from_millis(750),
        }
    }
}

/// Runtime errors produced by the log monitor lifecycle.
#[derive(thiserror::Error, Debug)]
pub enum LogMonitorError {
    #[error("log monitor already running")]
    AlreadyRunning,
    #[error("failed to watch directory {path:?}: {source}")]
    Watch {
        path: PathBuf,
        #[source]
        source: notify::Error,
    },
    #[error("log monitor task failed: {0}")]
    TaskJoin(#[from] tokio::task::JoinError),
}

/// Snapshot of the most recent screenshot event detected in the logs.
#[derive(Debug, Default)]
pub struct LogMonitorState {
    last_event: Option<LogEvent>,
}

impl LogMonitorState {
    pub fn last_event(&self) -> Option<LogEvent> {
        self.last_event.clone()
    }

    fn update_last_event(&mut self, event: LogEvent) {
        self.last_event = Some(event);
    }
}

/// Represents a log-derived event emitted by the monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEvent {
    pub log_file: PathBuf,
    pub screenshot: ScreenshotEvent,
}

/// Background monitor that tails VRChat log files and emits screenshot events.
pub struct LogMonitor {
    config: LogMonitorConfig,
    state: Arc<RwLock<LogMonitorState>>,
    broadcaster: broadcast::Sender<LogEvent>,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    task_handle: Mutex<Option<JoinHandle<()>>>,
}

impl LogMonitor {
    pub fn new(config: LogMonitorConfig) -> Self {
        let (broadcaster, _) = broadcast::channel(64);
        Self {
            config,
            state: Arc::new(RwLock::new(LogMonitorState::default())),
            broadcaster,
            shutdown_tx: Mutex::new(None),
            task_handle: Mutex::new(None),
        }
    }

    pub async fn start(&self) -> Result<(), LogMonitorError> {
        if self.task_handle.lock().is_some() {
            return Err(LogMonitorError::AlreadyRunning);
        }

        if let Err(err) = std::fs::create_dir_all(&self.config.directory) {
            warn!(error = %err, dir = %self.config.directory.display(), "Failed to create log directory");
        }

        let config = self.config.clone();
        let state = Arc::clone(&self.state);
        let broadcaster = self.broadcaster.clone();
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        *self.shutdown_tx.lock() = Some(shutdown_tx);

        let handle = tokio::spawn(async move {
            if let Err(err) = run_monitor(config, state, broadcaster, shutdown_rx).await {
                error!(error = %err, "Log monitor terminated unexpectedly");
            }
        });

        *self.task_handle.lock() = Some(handle);
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), LogMonitorError> {
        if let Some(tx) = self.shutdown_tx.lock().take() {
            let _ = tx.send(());
        }

        let handle = { self.task_handle.lock().take() };
        if let Some(handle) = handle {
            handle.await?;
        }

        Ok(())
    }

    pub fn latest_event(&self) -> Option<LogEvent> {
        self.state.read().last_event()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<LogEvent> {
        self.broadcaster.subscribe()
    }

    pub fn directory(&self) -> &Path {
        &self.config.directory
    }

    pub fn is_running(&self) -> bool {
        self.task_handle.lock().is_some()
    }
}

async fn run_monitor(
    config: LogMonitorConfig,
    state: Arc<RwLock<LogMonitorState>>,
    broadcaster: broadcast::Sender<LogEvent>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> anyhow::Result<()> {
    let parser = ScreenshotParser::new();
    let (notify_tx, mut notify_rx) = mpsc::unbounded_channel();

    let watcher = create_watcher(&config, notify_tx).map_err(anyhow::Error::from)?;
    info!(dir = %config.directory.display(), "Log monitor watching VRChat logs");

    let mut cursors: HashMap<PathBuf, u64> = HashMap::new();
    if let Err(err) = perform_scan(&config, &parser, &mut cursors, &state, &broadcaster).await {
        warn!(error = %err, "Initial log scan failed");
    }

    let mut tick = interval(config.poll_interval);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            biased;
            _ = &mut shutdown_rx => {
                debug!("Log monitor received shutdown signal");
                break;
            }
            Some(event) = notify_rx.recv() => {
                match event {
                    Ok(_evt) => {
                        if let Err(err) = perform_scan(&config, &parser, &mut cursors, &state, &broadcaster).await {
                            warn!(error = %err, "Log monitor scan failed");
                        }
                    }
                    Err(err) => warn!(error = %err, "Watcher error"),
                }
            }
            _ = tick.tick() => {
                if let Err(err) = perform_scan(&config, &parser, &mut cursors, &state, &broadcaster).await {
                    warn!(error = %err, "Log monitor periodic scan failed");
                }
            }
        }
    }

    drop(watcher);
    info!("Log monitor stopped");
    Ok(())
}

fn create_watcher(
    config: &LogMonitorConfig,
    notify_tx: mpsc::UnboundedSender<notify::Result<notify::Event>>,
) -> Result<RecommendedWatcher, LogMonitorError> {
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = notify_tx.send(res);
    })
    .map_err(|source| LogMonitorError::Watch {
        path: config.directory.clone(),
        source,
    })?;

    watcher
        .watch(&config.directory, RecursiveMode::NonRecursive)
        .map_err(|source| LogMonitorError::Watch {
            path: config.directory.clone(),
            source,
        })?;

    Ok(watcher)
}

async fn perform_scan(
    config: &LogMonitorConfig,
    parser: &ScreenshotParser,
    cursors: &mut HashMap<PathBuf, u64>,
    state: &Arc<RwLock<LogMonitorState>>,
    broadcaster: &broadcast::Sender<LogEvent>,
) -> anyhow::Result<()> {
    let files = list_log_files(config).await?;
    let current: HashSet<PathBuf> = files.iter().cloned().collect();
    cursors.retain(|path, _| current.contains(path));

    for path in files {
        let cursor = cursors.entry(path.clone()).or_insert(0);
        let (next_offset, lines) = read_new_lines(&path, *cursor).await?;
        if next_offset < *cursor {
            debug!(file = %path.display(), "Log file truncated, resetting cursor");
            *cursor = 0;
            continue;
        }
        
        // Log when we start reading a new file or find new lines
        if *cursor == 0 {
            info!(file = %path.display(), "Started monitoring log file");
        } else if !lines.is_empty() {
            debug!(file = %path.display(), new_lines = lines.len(), "Read new lines from log file");
        }
        
        *cursor = next_offset;

        for line in lines {
            if let Some(screenshot) = parser.parse_line(&line) {
                let event = LogEvent {
                    log_file: path.clone(),
                    screenshot,
                };

                info!(
                    file = %path.display(),
                    screenshot_path = %event.screenshot.local_path.display(),
                    "Screenshot event detected"
                );

                {
                    let mut guard = state.write();
                    guard.update_last_event(event.clone());
                }

                if let Err(err) = broadcaster.send(event) {
                    debug!(error = %err, "No active log monitor subscribers");
                }
            }
        }
    }

    Ok(())
}

async fn list_log_files(config: &LogMonitorConfig) -> anyhow::Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(&config.directory).await.with_context(|| {
        format!(
            "Failed to read log directory: {}",
            config.directory.display()
        )
    })?;

    let mut files = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if entry
            .file_type()
            .await
            .map(|ft| ft.is_file())
            .unwrap_or(false)
            && matches_log_file(&path, config)
        {
            files.push(path);
        }
    }

    files.sort();
    Ok(files)
}

fn matches_log_file(path: &Path, config: &LogMonitorConfig) -> bool {
    match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => {
            name.starts_with(&config.filename_prefix) && name.ends_with(&config.file_extension)
        }
        None => false,
    }
}

async fn read_new_lines(path: &Path, offset: u64) -> anyhow::Result<(u64, Vec<String>)> {
    let metadata = fs::metadata(path).await?;
    let mut start = offset;
    if metadata.len() < offset {
        start = 0;
    }

    let file = fs::OpenOptions::new().read(true).open(path).await?;
    let mut reader = BufReader::new(file);
    reader.seek(std::io::SeekFrom::Start(start)).await?;

    let mut lines = Vec::new();
    loop {
        let mut buffer = String::new();
        let bytes = reader.read_line(&mut buffer).await?;
        if bytes == 0 {
            break;
        }
        if buffer.ends_with('\n') {
            buffer.pop();
            if buffer.ends_with('\r') {
                buffer.pop();
            }
        }
        lines.push(buffer);
    }

    let position = reader.stream_position().await?;
    Ok((position, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone, Utc};
    use tempfile::tempdir;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn detects_screenshot_events_from_log_file() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("output_log_2025-11-08.txt");
        let mut file = tokio::fs::File::create(&log_path).await.unwrap();
        let line = "2025.11.08 15:27:23 Debug      -  [VRC Camera] Took screenshot to: C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_2025-11-08_15-27-23.349_2560x1440.png\n";
        file.write_all(line.as_bytes()).await.unwrap();
        drop(file);

        let config = LogMonitorConfig {
            directory: dir.path().to_path_buf(),
            filename_prefix: "output_log_".into(),
            file_extension: ".txt".into(),
            poll_interval: Duration::from_millis(10),
        };

        let state = Arc::new(RwLock::new(LogMonitorState::default()));
        let (tx, _rx) = broadcast::channel(8);
        let parser = ScreenshotParser::new();
        let mut cursors = HashMap::new();

        perform_scan(&config, &parser, &mut cursors, &state, &tx)
            .await
            .unwrap();

        let last_event = state.read().last_event().expect("event expected");
        assert_eq!(last_event.log_file, log_path);
        assert_eq!(
            last_event.screenshot.local_path,
            PathBuf::from(
                "C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_2025-11-08_15-27-23.349_2560x1440.png",
            )
        );
        let expected_local = Local
            .with_ymd_and_hms(2025, 11, 8, 15, 27, 23)
            .single()
            .unwrap();
        assert_eq!(
            last_event.screenshot.timestamp_utc,
            expected_local.with_timezone(&Utc)
        );
    }

    #[tokio::test]
    async fn retains_cursors_between_scans() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("output_log_2025-11-08.txt");
        let mut file = tokio::fs::File::create(&log_path).await.unwrap();
        file.write_all(b"2025.11.08 15:00:00 Debug      -  [VRC Camera] Took screenshot to: C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_one.png\n")
            .await
            .unwrap();
        drop(file);

        let config = LogMonitorConfig {
            directory: dir.path().to_path_buf(),
            filename_prefix: "output_log_".into(),
            file_extension: ".txt".into(),
            poll_interval: Duration::from_millis(10),
        };
        let state = Arc::new(RwLock::new(LogMonitorState::default()));
        let (tx, _rx) = broadcast::channel(8);
        let parser = ScreenshotParser::new();
        let mut cursors = HashMap::new();

        perform_scan(&config, &parser, &mut cursors, &state, &tx)
            .await
            .unwrap();
        assert!(cursors.get(&log_path).copied().unwrap_or(0) > 0);

        let mut file = tokio::fs::OpenOptions::new()
            .append(true)
            .open(&log_path)
            .await
            .unwrap();
        file.write_all(b"2025.11.08 15:05:00 Debug      -  [VRC Camera] Took screenshot to: C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_two.png\n")
            .await
            .unwrap();
        drop(file);

        perform_scan(&config, &parser, &mut cursors, &state, &tx)
            .await
            .unwrap();

        let events = state.read().last_event().unwrap();
        assert_eq!(
            events.screenshot.local_path,
            PathBuf::from("C:/Users/TestUser/Pictures/VRChat/2025-11/VRChat_two.png")
        );
    }

    #[test]
    fn matches_expected_log_files() {
        let config = LogMonitorConfig::default();
        assert!(matches_log_file(
            Path::new("output_log_2024-11-10.txt"),
            &config
        ));
        assert!(!matches_log_file(Path::new("another_file.log"), &config));
    }
}
