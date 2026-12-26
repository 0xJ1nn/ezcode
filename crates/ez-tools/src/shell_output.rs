//! Trims long shell output for the model and saves the full text to disk.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Maximum lines sent directly to the model before trimming the middle.
const MAX_LINES: usize = 2_000;
/// Maximum bytes sent directly to the model before trimming the middle.
const MAX_BYTES: usize = 48 * 1024;
/// Lines kept at the start when line-count trimming triggers.
const HEAD_LINES: usize = 400;
/// Lines kept at the end when line-count trimming triggers.
const TAIL_LINES: usize = 1_600;
/// Bytes kept at the start when byte-size trimming triggers.
const HEAD_BYTES: usize = 12 * 1024;
/// Bytes kept at the end when byte-size trimming triggers.
const TAIL_BYTES: usize = 36 * 1024;
/// Counter that keeps saved output filenames unique inside one process.
static LOG_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns `text` unchanged when within limits, or head + tail with a pointer to the full log.
pub(crate) async fn trim_for_model(text: String) -> String {
    let line_count = text.lines().count();
    if line_count <= MAX_LINES && text.len() <= MAX_BYTES {
        return text;
    }
    let saved = save_full_output(&text).await;
    format_trimmed(&text, line_count, saved.as_deref())
}

fn format_trimmed(text: &str, line_count: usize, saved: Option<&std::path::Path>) -> String {
    let trimmed = if line_count > MAX_LINES {
        trim_lines(text, line_count)
    } else {
        trim_bytes(text)
    };
    let where_note = match saved {
        Some(path) => format!("full output saved to {}", path.display()),
        None => "could not save full output to disk".to_owned(),
    };
    let omitted_lines = line_count.saturating_sub(trimmed.kept_lines);
    let omitted_bytes = text.len().saturating_sub(trimmed.body.len());
    format!(
        "{}\n[output truncated: {omitted_lines} lines / {omitted_bytes} bytes omitted; {where_note}]\n{}",
        trimmed.head, trimmed.tail
    )
}

struct Trimmed<'a> {
    head: &'a str,
    tail: &'a str,
    body: String,
    kept_lines: usize,
}

fn trim_lines(text: &str, line_count: usize) -> Trimmed<'_> {
    let mut head_end = 0usize;
    let mut tail_start = text.len();
    let tail_from = line_count.saturating_sub(TAIL_LINES);
    let mut offset = 0usize;
    for (idx, part) in text.split_inclusive('\n').enumerate() {
        if idx < HEAD_LINES {
            head_end = offset + part.len();
        }
        if idx == tail_from {
            tail_start = offset;
        }
        offset += part.len();
    }
    let head = &text[..head_end];
    let tail = &text[tail_start.max(head_end)..];
    let mut body = String::with_capacity(head.len() + tail.len());
    body.push_str(head);
    body.push_str(tail);
    let kept_lines = head.lines().count() + tail.lines().count();
    Trimmed {
        head: head.trim_end_matches('\n'),
        tail,
        body,
        kept_lines,
    }
}

fn trim_bytes(text: &str) -> Trimmed<'_> {
    let head_end = floor_char_boundary(text, HEAD_BYTES);
    let tail_start = ceil_char_boundary(text, text.len().saturating_sub(TAIL_BYTES)).max(head_end);
    let head = &text[..head_end];
    // A cut just before a line break shows nothing of that line.
    let cut = &text[tail_start..];
    let tail = cut
        .strip_prefix("\r\n")
        .or_else(|| cut.strip_prefix('\n'))
        .unwrap_or(cut);
    let mut body = String::with_capacity(head.len() + tail.len());
    body.push_str(head);
    body.push_str(tail);
    let kept_lines = head.lines().count() + tail.lines().count();
    Trimmed {
        head: head.trim_end_matches('\n'),
        tail,
        body,
        kept_lines,
    }
}

fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut at = index.min(text.len());
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn ceil_char_boundary(text: &str, index: usize) -> usize {
    let mut at = index.min(text.len());
    while at < text.len() && !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

async fn save_full_output(text: &str) -> Option<PathBuf> {
    let data = text.to_owned();
    tokio::task::spawn_blocking(move || save_full_output_sync(&data))
        .await
        .ok()
        .flatten()
}

/// The real path of an output saved earlier, so the model can read the part it was not shown.
pub(crate) async fn saved(path: &str) -> Option<PathBuf> {
    let dir = tokio::fs::canonicalize(output_dir()).await.ok()?;
    let file = tokio::fs::canonicalize(path).await.ok()?;
    file.starts_with(dir).then_some(file)
}

fn save_full_output_sync(text: &str) -> Option<PathBuf> {
    let id = LOG_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = output_dir();
    create_private_dir(&dir)?;
    let path = dir.join(format!("output-{}-{id}.log", std::process::id()));
    let mut file = open_private_file(&path)?;
    std::io::Write::write_all(&mut file, text.as_bytes()).ok()?;
    Some(path)
}

#[cfg(unix)]
fn output_dir() -> PathBuf {
    let uid = rustix::process::geteuid().as_raw();
    std::env::temp_dir().join(format!("ezcode-shell-{uid}"))
}

#[cfg(not(unix))]
fn output_dir() -> PathBuf {
    std::env::temp_dir().join("ezcode-shell")
}

#[cfg(unix)]
fn create_private_dir(dir: &std::path::Path) -> Option<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .ok()?;
    let meta = std::fs::symlink_metadata(dir).ok()?;
    if !meta.file_type().is_dir() || (meta.permissions().mode() & 0o077 != 0) {
        return None;
    }
    Some(())
}

#[cfg(windows)]
fn create_private_dir(dir: &std::path::Path) -> Option<()> {
    std::fs::create_dir_all(dir).ok()?;
    ez_sandbox::win_acl::restrict_to_current_user(dir).then_some(())
}

#[cfg(not(any(unix, windows)))]
fn create_private_dir(dir: &std::path::Path) -> Option<()> {
    std::fs::create_dir_all(dir).ok()
}

#[cfg(unix)]
fn open_private_file(path: &std::path::Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .ok()
}

#[cfg(not(unix))]
fn open_private_file(path: &std::path::Path) -> Option<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn short_output_is_returned_unchanged() {
        assert_eq!(trim_for_model("hello\nworld\n".to_owned()).await, "hello\nworld\n");
    }

    #[tokio::test]
    async fn long_line_output_is_trimmed_and_saved_to_disk() {
        let full: String = (1..=2_500).map(|n| format!("line-{n}\n")).collect();
        let trimmed = trim_for_model(full.clone()).await;
        assert!(trimmed.contains("line-1\n"));
        assert!(trimmed.contains("line-2500\n"));
        assert!(!trimmed.contains("\nline-600\n"));
        assert!(trimmed.contains("[output truncated: 500 lines /"));
        let marker = "full output saved to ";
        let start = trimmed.find(marker).map(|i| i + marker.len()).unwrap_or(0);
        let end = trimmed[start..].find(']').map(|i| start + i).unwrap_or(start);
        let path = PathBuf::from(&trimmed[start..end]);
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(full.as_str()));
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn wide_single_line_output_is_trimmed_by_bytes() {
        let full = "a".repeat(MAX_BYTES + 2_000);
        let trimmed = trim_for_model(full.clone()).await;
        assert!(trimmed.contains("[output truncated:"));
        assert!(trimmed.len() < full.len());
        let marker = "full output saved to ";
        let start = trimmed.find(marker).map(|i| i + marker.len()).unwrap_or(0);
        let end = trimmed[start..].find(']').map(|i| start + i).unwrap_or(start);
        let path = PathBuf::from(&trimmed[start..end]);
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some(full.as_str()));
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn line_trimming_counts_omitted_lines_with_and_without_a_final_newline() {
        let with: String = (1..=MAX_LINES + 500).map(|n| format!("line-{n}\n")).collect();
        for full in [with.clone(), with.trim_end_matches('\n').to_owned()] {
            let trimmed = trim_for_model(full.clone()).await;
            assert!(trimmed.contains("[output truncated: 500 lines /"), "{trimmed}");
            remove_saved(&trimmed);
        }
    }

    #[tokio::test]
    async fn byte_trimming_counts_omitted_lines_when_cutting_inside_a_line() {
        let with: String = (1..=1_000).map(|n| format!("{n:059}\n")).collect();
        // HEAD_BYTES lands 48 bytes into line 205, TAIL_BYTES 36 bytes into line 386.
        for full in [with.clone(), with.trim_end_matches('\n').to_owned()] {
            let trimmed = trim_for_model(full.clone()).await;
            assert!(trimmed.contains("[output truncated: 180 lines /"), "{trimmed}");
            remove_saved(&trimmed);
        }
    }

    #[tokio::test]
    async fn byte_trimming_does_not_count_a_line_it_only_shows_the_end_of() {
        let full: String = (1..=300).map(|n| format!("{n:0190}\n")).collect();
        let trimmed = trim_for_model(full).await;
        assert!(trimmed.contains("[output truncated: 42 lines /"), "{trimmed}");
        remove_saved(&trimmed);
    }

    fn remove_saved(text: &str) {
        let marker = "full output saved to ";
        let Some(start) = text.find(marker).map(|i| i + marker.len()) else {
            return;
        };
        let end = text[start..].find(']').map(|i| start + i).unwrap_or(start);
        let _ = std::fs::remove_file(&text[start..end]);
    }
}
