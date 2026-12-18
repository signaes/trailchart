//! SQLite persistence: the connection and migration plumbing.
//!
//! One writer rule: only this type touches the database. The CLI and the HTTP
//! server both go through [`Store`], so the state machine is the only way a card
//! can change.

use std::path::Path;

use rusqlite::Connection;

use crate::store::error::StoreError;
use crate::store::migrations;

/// Where cards land when the caller does not name a project.
pub const DEFAULT_PROJECT: &str = "main";

/// The database handle.
pub struct Store {
    pub(super) conn: Connection,
}

impl Store {
    /// Open (or create) a database file, creating parent directories.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                StoreError::Invalid(format!("cannot create {}: {e}", parent.display()))
            })?;
        }
        Self::configure(Connection::open(path)?)
    }

    /// An in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::configure(Connection::open_in_memory()?)
    }

    fn configure(conn: Connection) -> Result<Self, StoreError> {
        // WAL keeps readers from blocking the single writer; the pragma returns
        // a row ("wal", or "memory" for in-memory databases), so read and drop it.
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        conn.execute_batch(
            "PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;",
        )?;
        migrations::apply(&conn)?;
        Ok(Self { conn })
    }
}
