use crate::clipboard::{ClipboardContent, ClipboardEntry, ClipboardSource, ImageData};
use rusqlite::{params, Connection, Result as SqlResult};
use std::path::Path;
use std::sync::Mutex;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DatabaseError {
    #[error("Database error: {0}")]
    SqlError(#[from] rusqlite::Error),
    #[error("Entry not found: {0}")]
    NotFound(String),
    #[error("Lock error")]
    LockError,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Open or create database at the given path
    pub fn open(path: &Path) -> Result<Self, DatabaseError> {
        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }

        let conn = Connection::open(path)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.initialize()?;
        Ok(db)
    }

    /// Initialize database schema
    fn initialize(&self) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS clipboard_entries (
                id TEXT PRIMARY KEY,
                content_type TEXT NOT NULL CHECK(content_type IN ('text', 'image')),
                text_content TEXT,
                image_filename TEXT,
                image_width INTEGER,
                image_height INTEGER,
                image_size_bytes INTEGER,
                image_mime_type TEXT,
                source_type TEXT NOT NULL CHECK(source_type IN ('local', 'remote')),
                source_device_name TEXT,
                source_ip TEXT,
                preview_text TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_created_at ON clipboard_entries(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_pinned ON clipboard_entries(pinned);

            CREATE TABLE IF NOT EXISTS trusted_devices (
                ip TEXT PRIMARY KEY,
                device_name TEXT NOT NULL,
                added_at INTEGER NOT NULL,
                last_seen INTEGER
            );

            CREATE TABLE IF NOT EXISTS pending_approvals (
                id TEXT PRIMARY KEY,
                sender_device_name TEXT NOT NULL,
                sender_ip TEXT NOT NULL,
                content_type TEXT NOT NULL,
                text_content TEXT,
                image_filename TEXT,
                image_width INTEGER,
                image_height INTEGER,
                image_size_bytes INTEGER,
                timestamp INTEGER NOT NULL,
                received_at INTEGER NOT NULL
            );
            "#,
        )?;

        Ok(())
    }

    /// Insert a new clipboard entry
    pub fn insert_entry(&self, entry: &ClipboardEntry) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        let (content_type, text_content, img_filename, img_width, img_height, img_size, img_mime) =
            match &entry.content {
                ClipboardContent::Text(text) => {
                    ("text", Some(text.as_str()), None, None, None, None, None)
                }
                ClipboardContent::Image(img) => (
                    "image",
                    None,
                    Some(img.filename.as_str()),
                    Some(img.width as i64),
                    Some(img.height as i64),
                    Some(img.size_bytes as i64),
                    Some(img.mime_type.as_str()),
                ),
            };

        let (source_type, source_device_name, source_ip) = match &entry.source {
            ClipboardSource::Local => ("local", None, None),
            ClipboardSource::Remote { device_name, ip } => {
                ("remote", Some(device_name.as_str()), Some(ip.as_str()))
            }
        };

        conn.execute(
            r#"
            INSERT INTO clipboard_entries (
                id, content_type, text_content,
                image_filename, image_width, image_height, image_size_bytes, image_mime_type,
                source_type, source_device_name, source_ip,
                preview_text, pinned, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            "#,
            params![
                entry.id,
                content_type,
                text_content,
                img_filename,
                img_width,
                img_height,
                img_size,
                img_mime,
                source_type,
                source_device_name,
                source_ip,
                entry.preview_text,
                entry.pinned as i32,
                entry.created_at,
            ],
        )?;

        Ok(())
    }

    /// Get clipboard history with pagination
    pub fn get_history(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ClipboardEntry>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        let mut stmt = conn.prepare(
            r#"
            SELECT id, content_type, text_content,
                   image_filename, image_width, image_height, image_size_bytes, image_mime_type,
                   source_type, source_device_name, source_ip,
                   preview_text, pinned, created_at
            FROM clipboard_entries
            ORDER BY pinned DESC, created_at DESC
            LIMIT ?1 OFFSET ?2
            "#,
        )?;

        let entries = stmt
            .query_map(params![limit as i64, offset as i64], |row| {
                self.row_to_entry(row)
            })?
            .collect::<SqlResult<Vec<_>>>()?;

        Ok(entries)
    }

    /// Get a single entry by ID
    pub fn get_entry(&self, id: &str) -> Result<ClipboardEntry, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        let mut stmt = conn.prepare(
            r#"
            SELECT id, content_type, text_content,
                   image_filename, image_width, image_height, image_size_bytes, image_mime_type,
                   source_type, source_device_name, source_ip,
                   preview_text, pinned, created_at
            FROM clipboard_entries
            WHERE id = ?1
            "#,
        )?;

        stmt.query_row(params![id], |row| self.row_to_entry(row))
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => DatabaseError::NotFound(id.to_string()),
                _ => DatabaseError::SqlError(e),
            })
    }

    /// Delete an entry by ID
    pub fn delete_entry(&self, id: &str) -> Result<Option<ClipboardEntry>, DatabaseError> {
        // First get the entry to return image filename if needed
        let entry = self.get_entry(id).ok();

        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;
        conn.execute("DELETE FROM clipboard_entries WHERE id = ?1", params![id])?;

        Ok(entry)
    }

    /// Set pinned status for an entry
    pub fn set_pinned(&self, id: &str, pinned: bool) -> Result<(), DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        let rows = conn.execute(
            "UPDATE clipboard_entries SET pinned = ?1 WHERE id = ?2",
            params![pinned as i32, id],
        )?;

        if rows == 0 {
            return Err(DatabaseError::NotFound(id.to_string()));
        }

        Ok(())
    }

    /// Clear history, optionally keeping pinned entries
    pub fn clear_history(&self, keep_pinned: bool) -> Result<Vec<String>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        // Get image filenames to delete
        let mut stmt = if keep_pinned {
            conn.prepare(
                "SELECT image_filename FROM clipboard_entries WHERE pinned = 0 AND image_filename IS NOT NULL",
            )?
        } else {
            conn.prepare(
                "SELECT image_filename FROM clipboard_entries WHERE image_filename IS NOT NULL",
            )?
        };

        let filenames: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .collect::<SqlResult<Vec<_>>>()?;

        // Delete entries
        if keep_pinned {
            conn.execute("DELETE FROM clipboard_entries WHERE pinned = 0", [])?;
        } else {
            conn.execute("DELETE FROM clipboard_entries", [])?;
        }

        Ok(filenames)
    }

    /// Search history by text content
    pub fn search(&self, query: &str) -> Result<Vec<ClipboardEntry>, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        let search_pattern = format!("%{}%", query);

        let mut stmt = conn.prepare(
            r#"
            SELECT id, content_type, text_content,
                   image_filename, image_width, image_height, image_size_bytes, image_mime_type,
                   source_type, source_device_name, source_ip,
                   preview_text, pinned, created_at
            FROM clipboard_entries
            WHERE text_content LIKE ?1 OR preview_text LIKE ?1
            ORDER BY pinned DESC, created_at DESC
            LIMIT 100
            "#,
        )?;

        let entries = stmt
            .query_map(params![search_pattern], |row| self.row_to_entry(row))?
            .collect::<SqlResult<Vec<_>>>()?;

        Ok(entries)
    }

    /// Get entry count
    pub fn count(&self) -> Result<usize, DatabaseError> {
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM clipboard_entries", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    /// Enforce history limit by deleting oldest unpinned entries
    pub fn enforce_limit(&self, max_entries: usize) -> Result<Vec<String>, DatabaseError> {
        let count = self.count()?;
        if count <= max_entries {
            return Ok(vec![]);
        }

        let to_delete = count - max_entries;
        let conn = self.conn.lock().map_err(|_| DatabaseError::LockError)?;

        // Get image filenames of entries to delete
        let mut stmt = conn.prepare(
            r#"
            SELECT image_filename FROM clipboard_entries
            WHERE pinned = 0 AND image_filename IS NOT NULL
            ORDER BY created_at ASC
            LIMIT ?1
            "#,
        )?;

        let filenames: Vec<String> = stmt
            .query_map(params![to_delete as i64], |row| row.get(0))?
            .collect::<SqlResult<Vec<_>>>()?;

        // Delete oldest unpinned entries
        conn.execute(
            r#"
            DELETE FROM clipboard_entries WHERE id IN (
                SELECT id FROM clipboard_entries
                WHERE pinned = 0
                ORDER BY created_at ASC
                LIMIT ?1
            )
            "#,
            params![to_delete as i64],
        )?;

        Ok(filenames)
    }

    /// Convert a database row to ClipboardEntry
    fn row_to_entry(&self, row: &rusqlite::Row) -> SqlResult<ClipboardEntry> {
        let content_type: String = row.get(1)?;
        let content = if content_type == "text" {
            ClipboardContent::Text(row.get(2)?)
        } else {
            ClipboardContent::Image(ImageData {
                filename: row.get(3)?,
                width: row.get::<_, i64>(4)? as u32,
                height: row.get::<_, i64>(5)? as u32,
                size_bytes: row.get::<_, i64>(6)? as u64,
                mime_type: row.get(7)?,
            })
        };

        let source_type: String = row.get(8)?;
        let source = if source_type == "local" {
            ClipboardSource::Local
        } else {
            ClipboardSource::Remote {
                device_name: row.get(9)?,
                ip: row.get(10)?,
            }
        };

        Ok(ClipboardEntry {
            id: row.get(0)?,
            content,
            source,
            preview_text: row.get(11)?,
            pinned: row.get::<_, i32>(12)? != 0,
            created_at: row.get(13)?,
        })
    }
}
