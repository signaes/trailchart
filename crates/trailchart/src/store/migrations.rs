//! Schema migrations, applied once per database.
//!
//! Each entry runs exactly once and bumps `PRAGMA user_version`, so a board
//! created months ago upgrades in place and a fresh one reaches the same shape
//! by the same steps. Never edit a migration that has shipped: add the next one.

use rusqlite::Connection;

use crate::store::error::StoreError;

/// The schema history; the index plus one is the version in `user_version`.
///
/// The first entry must stay idempotent (`CREATE ... IF NOT EXISTS`): boards
/// created before migrations existed sit at version 0 with their tables already
/// present, and replaying it has to be a no-op.
const MIGRATIONS: &[&str] = &[
    include_str!("schema.sql"),
    include_str!("migrations/002_projects.sql"),
    include_str!("migrations/003_created_events.sql"),
    include_str!("migrations/004_token_project.sql"),
    include_str!("migrations/005_main_project.sql"),
    include_str!("migrations/006_reviews.sql"),
];

/// Bring the database up to the newest schema.
pub fn apply(conn: &Connection) -> Result<(), StoreError> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let target = MIGRATIONS.len() as i64;
    if current > target {
        return Err(StoreError::Corrupt(format!(
            "this database was written by a newer trailchart (schema {current}, this build knows {target})"
        )));
    }
    // `skip` is the whole point: a database already at version N only sees the
    // rest, so an upgrade and a fresh create end in the same place.
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}
