//! One writer at a time: an exclusive advisory lock on the project directory.
//!
//! A file board has no version column and no transaction. Two agents on one
//! machine would otherwise read the same card, both find it idle, and both
//! write a claim: one silently overwrites the other. The lock makes the
//! read-modify-write of one card atomic; git remains the arbitration between
//! machines, where a lock cannot reach.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// An exclusive lock, released when the value is dropped.
///
/// The field keeps the descriptor open: the lock is tied to the open file, so
/// closing it early would release the lock.
pub struct Lock {
    file: File,
}

/// Take the lock, waiting for whoever holds it.
pub fn take(path: &Path) -> io::Result<Lock> {
    lock(path, false)?.ok_or_else(|| io::Error::other("a blocking lock never reports a miss"))
}

/// Take the lock only if nobody holds it. `Ok(None)` means it is busy.
///
/// Only tests need to ask without waiting: a real writer wants the lock, not a
/// report that someone else has it.
#[cfg(test)]
pub fn try_take(path: &Path) -> io::Result<Option<Lock>> {
    lock(path, true)
}

fn lock(path: &Path, nonblocking: bool) -> io::Result<Option<Lock>> {
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    if nonblocking {
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(err)) => return Err(err),
        }
    } else {
        file.lock()?;
    }
    Ok(Some(Lock { file }))
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("trailchart-lock-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_lock_is_exclusive_and_dropping_it_releases() {
        let path = temp_dir().join(".lock");
        let held = take(&path).expect("a fresh file is lockable");
        assert!(
            try_take(&path).expect("a second open is allowed").is_none(),
            "a held lock must refuse a second writer"
        );

        drop(held);
        assert!(
            try_take(&path).expect("the file still exists").is_some(),
            "dropping the guard must release the lock"
        );
    }
}
