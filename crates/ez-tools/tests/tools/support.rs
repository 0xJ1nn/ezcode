//! What every tool's tests share: temporary directories, a context and result checks.

use ez_protocol::ToolResult;
use ez_tools::Context;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio_util::sync::CancellationToken;

/// A directory in the system temp folder, removed when the test ends.
pub struct TempDir {
    /// Where it is.
    pub path: PathBuf,
}

impl TempDir {
    /// Creates an empty directory named after the test.
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ez-tools-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        create_dir(&path);
        Self { path }
    }

    /// Writes a file, with the directories it needs.
    pub fn file(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            create_dir(parent);
        }
        let written = std::fs::write(&path, contents);
        assert!(written.is_ok(), "cannot write {}: {written:?}", path.display());
        path
    }

    /// Creates a directory.
    pub fn dir(&self, name: &str) -> PathBuf {
        let path = self.path.join(name);
        create_dir(&path);
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Creates a directory, failing the test with the path when it cannot.
fn create_dir(path: &Path) {
    let created = std::fs::create_dir_all(path);
    assert!(created.is_ok(), "cannot create {}: {created:?}", path.display());
}

/// The context a call runs in, with a token no test cancelled yet.
pub fn context(cwd: &Path) -> Context {
    Context {
        cwd: cwd.to_path_buf(),
        cancel: CancellationToken::new(),
        env: ez_protocol::Environment::current(),
        readable: Vec::new(),
        closed: ez_tools::ClosedFiles::default(),
        fence: None,
        sites: None,
    }
}

/// The text a successful result carries, or an empty string for an error.
pub fn output(result: &ToolResult) -> &str {
    match result {
        ToolResult::Ok { output } => output.as_str().unwrap_or_default(),
        ToolResult::Pictures { text, .. } => text,
        ToolResult::Error { .. } => "",
    }
}

/// Fails unless the result is an error naming what went wrong.
pub fn assert_error(result: &ToolResult, expected: &str) {
    assert!(
        matches!(result, ToolResult::Error { message } if message.contains(expected)),
        "expected an error naming {expected}, got {result:?}"
    );
}
