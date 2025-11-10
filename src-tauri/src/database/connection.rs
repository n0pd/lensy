use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use parking_lot::{Mutex, MutexGuard};
use rusqlite::Connection;

use super::schema;

#[derive(Clone, Debug)]
pub struct DatabaseConfig {
    pub path: PathBuf,
}

impl DatabaseConfig {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default() -> Self {
        Self {
            path: default_database_path(),
        }
    }
}

#[derive(Debug)]
pub struct Database {
    config: DatabaseConfig,
    connection: Mutex<Connection>,
}

impl Database {
    pub fn open(config: DatabaseConfig) -> Result<Self> {
        if let Some(parent) = config.path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!(
                    "Failed to create database directory: {}",
                    parent.display()
                )
            })?;
        }

        let connection = Connection::open(&config.path).with_context(|| {
            format!("Failed to open SQLite database at {}", config.path.display())
        })?;

        schema::enable_pragmas(&connection)
            .with_context(|| "Failed to apply SQLite PRAGMA settings".to_string())?;
        schema::apply_migrations(&connection)
            .with_context(|| "Failed to apply database migrations".to_string())?;

        Ok(Self {
            config,
            connection: Mutex::new(connection),
        })
    }

    pub fn open_default() -> Result<Self> {
        Self::open(DatabaseConfig::default())
    }

    pub fn path(&self) -> &Path {
        &self.config.path
    }

    pub fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock()
    }

    pub fn with_connection<F, R>(&self, f: F) -> Result<R>
    where
        F: FnOnce(&Connection) -> Result<R>,
    {
        let conn = self.connection.lock();
        f(&conn)
    }
}

fn default_database_path() -> PathBuf {
    let prefix = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));

    prefix.join("lensy").join("photos.db")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn opens_database_at_custom_path() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.db");
        let config = DatabaseConfig::new(path.clone());
        let db = Database::open(config).expect("database should open");
        assert_eq!(db.path(), path);
    }

    #[test]
    fn with_connection_provides_access() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("test.db");
        let db = Database::open(DatabaseConfig::new(path)).unwrap();
        db.with_connection(|conn| {
            conn.query_row("SELECT 1", [], |_| Ok::<_, rusqlite::Error>(()))?;
            Ok(())
        })
        .unwrap();
    }
}
