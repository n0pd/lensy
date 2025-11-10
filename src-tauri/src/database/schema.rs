use rusqlite::{Connection, Error};

pub const CREATE_TABLE_PHOTOS: &str = r#"
CREATE TABLE IF NOT EXISTS photos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    filepath TEXT NOT NULL UNIQUE,
    filename TEXT NOT NULL,
    taken_at DATETIME NOT NULL,

    zoom_normalized REAL,
    aperture_normalized REAL,
    exposure_normalized REAL,
    distance_normalized REAL,

    zoom_min REAL,
    zoom_max REAL,
    aperture_min REAL,
    aperture_max REAL,
    exposure_range REAL,
    distance_min REAL,
    distance_max REAL,

    focal_length REAL,
    f_number REAL,
    exposure_compensation REAL,
    focus_distance REAL,

    af_mode TEXT,
    af_speed TEXT,
    tracking_speed TEXT,
    focus_lock INTEGER,
    stabilizer TEXT,
    position_mode TEXT,

    filesize INTEGER,
    width INTEGER,
    height INTEGER,

    thumbnail_path TEXT,

    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
"#;

pub const MIGRATION_ADD_THUMBNAIL_PATH: &str = r#"
ALTER TABLE photos ADD COLUMN thumbnail_path TEXT;
"#;

pub const CREATE_TABLE_TAGS: &str = r#"
CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    color TEXT DEFAULT '#3B82F6',
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
"#;

pub const CREATE_TABLE_PHOTO_TAGS: &str = r#"
CREATE TABLE IF NOT EXISTS photo_tags (
    photo_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (photo_id, tag_id),
    FOREIGN KEY (photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);
"#;

pub const CREATE_INDEXES: &[&str] = &[
    "CREATE INDEX IF NOT EXISTS idx_photos_taken_at ON photos(taken_at DESC);",
    "CREATE INDEX IF NOT EXISTS idx_photos_filepath ON photos(filepath);",
    "CREATE INDEX IF NOT EXISTS idx_photos_focal_length ON photos(focal_length);",
    "CREATE INDEX IF NOT EXISTS idx_photos_f_number ON photos(f_number);",
    "CREATE INDEX IF NOT EXISTS idx_photo_tags_photo ON photo_tags(photo_id);",
    "CREATE INDEX IF NOT EXISTS idx_photo_tags_tag ON photo_tags(tag_id);",
];

pub const CREATE_VIRTUAL_TABLE_PHOTOS_FTS: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS photos_fts USING fts5(
    filename,
    content='photos',
    content_rowid='id'
);
"#;

pub fn enable_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "foreign_keys", &"ON")?;

    if let Err(err) = conn.pragma_update(None, "journal_mode", &"WAL") {
        if !wal_unsupported(&err) {
            return Err(err);
        }
    }

    conn.pragma_update(None, "synchronous", &"NORMAL")?;
    Ok(())
}

fn wal_unsupported(err: &Error) -> bool {
    matches!(
        err,
        Error::SqliteFailure(_, Some(message)) if message.contains("cannot use WAL")
    )
}

pub fn apply_migrations(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(CREATE_TABLE_PHOTOS)?;
    conn.execute_batch(CREATE_TABLE_TAGS)?;
    conn.execute_batch(CREATE_TABLE_PHOTO_TAGS)?;
    for sql in CREATE_INDEXES {
        conn.execute(sql, [])?;
    }
    conn.execute_batch(CREATE_VIRTUAL_TABLE_PHOTOS_FTS)?;
    
    // Apply column migrations
    if !column_exists(conn, "photos", "thumbnail_path")? {
        conn.execute_batch(MIGRATION_ADD_THUMBNAIL_PATH)?;
    }
    
    Ok(())
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let query = format!("PRAGMA table_info({})", table);
    let mut stmt = conn.prepare(&query)?;
    let columns: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(columns.iter().any(|c| c == column))
}

