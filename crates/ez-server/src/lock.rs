//! The lock that keeps a user to one server.

use std::fs::File;
use std::io;
use std::path::Path;

/// Held by the server that runs.
#[derive(Debug)]
pub(crate) struct Lock(File);

impl Lock {
    /// Takes the lock. `None` when another server holds it.
    pub(crate) fn take(path: &Path) -> io::Result<Option<Self>> {
        let file = File::create(path)?;
        Ok(file.try_lock().is_ok().then_some(Self(file)))
    }
}

impl Drop for Lock {
    /// Closing the file is not enough: a program this server has just started may still have it open for a
    /// moment, and the next server would find the lock held.
    fn drop(&mut self) {
        // The system frees it at the latest when every copy is closed.
        let _ = self.0.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::Lock;

    #[test]
    fn the_next_server_gets_the_lock_while_a_child_of_the_last_one_has_the_file_open() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("ez-server-lock-{}", std::process::id()));
        let last = Lock::take(&path)?.ok_or(std::io::ErrorKind::WouldBlock)?;
        assert!(Lock::take(&path)?.is_none());
        let child = last.0.try_clone()?;
        drop(last);
        assert!(Lock::take(&path)?.is_some());
        drop(child);
        std::fs::remove_file(path)
    }
}
