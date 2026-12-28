use std::fs;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use ez_core::{Answer, Errand, Outcome, run_guest};
use tokio::sync::oneshot;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ez-core-guest-test-{}-{id}", std::process::id()));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn errand(dir: &Path, silence: Option<Duration>, size: Option<usize>) -> Errand {
    Errand {
        silence,
        size,
        overflow: dir.to_path_buf(),
    }
}

fn utf8(bytes: &[u8]) -> Result<String, String> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| "answer is not valid UTF-8".to_owned())
}

fn broken(reason: &str) -> Outcome<String> {
    Outcome::Broken {
        reason: reason.to_owned(),
    }
}

fn overflow_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|entries| entries.filter_map(Result::ok).map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

struct DropSignal(Option<oneshot::Sender<()>>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

#[tokio::test]
async fn ready_returns_checked_value() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |mut answer: Answer| async move {
            answer.write(b"hel").await.map_err(|err| err.to_string())?;
            answer.write(b"lo").await.map_err(|err| err.to_string())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Ready("hello".to_owned()));
}

#[tokio::test]
async fn panic_with_message_becomes_broken() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |_answer| async move {
            resume_unwind(Box::new("something broke"));
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, broken("it crashed: something broke"));
}

#[tokio::test]
async fn panic_without_message_becomes_broken() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |_answer| async move {
            resume_unwind(Box::new(42_i32));
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, broken("it crashed without a message"));
}

#[tokio::test]
async fn sync_panic_before_future_becomes_broken() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |_answer| -> std::future::Ready<Result<(), String>> {
            resume_unwind(Box::new(String::from("setup failed")));
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, broken("it crashed: setup failed"));
}

#[tokio::test]
async fn failure_returns_broken_with_reason() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |_answer| async move { Err("remote refused".to_owned()) },
        utf8,
    )
    .await;
    assert_eq!(outcome, broken("remote refused"));
}

#[tokio::test(start_paused = true)]
async fn silent_guest_is_late_after_limit() {
    let dir = TempDir::new();
    let limit = Duration::from_secs(5);
    let outcome = run_guest(
        errand(dir.path(), Some(limit), Some(16)),
        |_answer| async move { std::future::pending::<Result<(), String>>().await },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Late { after: limit });
}

#[tokio::test(start_paused = true)]
async fn alive_keeps_guest_running_beyond_silence_limit() {
    let dir = TempDir::new();
    let limit = Duration::from_secs(5);
    let outcome = run_guest(
        errand(dir.path(), Some(limit), Some(16)),
        |mut answer| async move {
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_secs(4)).await;
                answer.alive();
            }
            answer.write(b"done").await.map_err(|err| err.to_string())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Ready("done".to_owned()));
}

#[tokio::test(start_paused = true)]
async fn none_silence_never_times_out() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), None, Some(16)),
        |mut answer| async move {
            tokio::time::sleep(Duration::from_secs(60 * 60 * 24)).await;
            answer.write(b"ok").await.map_err(|err| err.to_string())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Ready("ok".to_owned()));
}

#[tokio::test(start_paused = true)]
async fn continuous_writer_is_never_late_while_writing() {
    let dir = TempDir::new();
    let limit = Duration::from_secs(2);
    let outcome = run_guest(
        errand(dir.path(), Some(limit), None),
        |mut answer| async move {
            for _ in 0..20 {
                tokio::time::sleep(Duration::from_secs(1)).await;
                answer.write(b"x").await.map_err(|err| err.to_string())?;
            }
            Ok(())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Ready("x".repeat(20)));
}

#[tokio::test]
async fn overflow_writes_full_ordered_answer_and_skips_check() {
    let dir = TempDir::new();
    let checked = Arc::new(AtomicBool::new(false));
    let checked_ref = Arc::clone(&checked);
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(5)),
        |mut answer| async move {
            answer.write(b"ab").await.map_err(|err| err.to_string())?;
            answer.write(b"cdef").await.map_err(|err| err.to_string())?;
            answer.write(b"ghi").await.map_err(|err| err.to_string())
        },
        move |bytes| {
            checked_ref.store(true, Ordering::SeqCst);
            utf8(bytes)
        },
    )
    .await;
    assert!(!checked.load(Ordering::SeqCst));
    let files = overflow_files(dir.path());
    assert_eq!(files.len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&files[0]).map(|file| file.permissions().mode() & 0o777);
        assert_eq!(mode.ok(), Some(0o600), "only the user can read it");
    }
    assert_eq!(fs::read(&files[0]).ok(), Some(b"abcdefghi".to_vec()));
    assert_eq!(
        outcome,
        Outcome::TooBig {
            beginning: b"abcde".to_vec(),
            kept: files[0].clone(),
        }
    );
}

#[tokio::test]
async fn exactly_size_bytes_is_ready() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(5)),
        |mut answer| async move {
            answer.write(b"ab").await.map_err(|err| err.to_string())?;
            answer.write(b"cde").await.map_err(|err| err.to_string())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Ready("abcde".to_owned()));
    assert!(overflow_files(dir.path()).is_empty());
}

#[tokio::test]
async fn failure_after_spill_deletes_partial_file() {
    let dir = TempDir::new();
    let outcome = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(3)),
        |mut answer| async move {
            answer.write(b"abcdef").await.map_err(|err| err.to_string())?;
            Err("aborted mid-stream".to_owned())
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, broken("aborted mid-stream"));
    assert!(overflow_files(dir.path()).is_empty());
}

#[tokio::test(start_paused = true)]
async fn late_after_spill_deletes_partial_file() {
    let dir = TempDir::new();
    let limit = Duration::from_secs(3);
    let outcome = run_guest(
        errand(dir.path(), Some(limit), Some(3)),
        |mut answer| async move {
            answer.write(b"abcdef").await.map_err(|err| err.to_string())?;
            std::future::pending::<Result<(), String>>().await
        },
        utf8,
    )
    .await;
    assert_eq!(outcome, Outcome::Late { after: limit });
    assert!(overflow_files(dir.path()).is_empty());
}

#[tokio::test]
async fn unwritable_overflow_returns_broken_even_when_guest_ignores_error() {
    let dir = TempDir::new();
    let blocker = dir.path().join("not-a-dir");
    assert!(fs::create_dir_all(dir.path()).is_ok());
    assert!(fs::write(&blocker, b"file").is_ok());
    let outcome = run_guest(
        errand(&blocker, Some(Duration::from_secs(5)), Some(2)),
        |mut answer| async move {
            let _ = answer.write(b"too much data").await;
            Ok(())
        },
        utf8,
    )
    .await;
    assert!(matches!(outcome, Outcome::Broken { .. }));
}

#[tokio::test]
async fn check_refusal_and_panic_become_broken() {
    let dir = TempDir::new();
    let refused = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |mut answer| async move { answer.write(&[0xff, 0xfe]).await.map_err(|err| err.to_string()) },
        utf8,
    )
    .await;
    assert_eq!(refused, broken("answer is not valid UTF-8"));

    let panicked = run_guest(
        errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
        |mut answer| async move { answer.write(b"ok").await.map_err(|err| err.to_string()) },
        |_| -> Result<String, String> { resume_unwind(Box::new("bad check")) },
    )
    .await;
    assert_eq!(panicked, broken("it crashed: bad check"));
}

#[tokio::test]
async fn dropping_the_future_ends_the_work_and_deletes_its_file() {
    let dir = TempDir::new();
    let (started_tx, started_rx) = oneshot::channel();
    let (dropped_tx, dropped_rx) = oneshot::channel();
    let mut future = Box::pin(run_guest(
        errand(dir.path(), None, Some(3)),
        |mut answer| async move {
            let _guard = DropSignal(Some(dropped_tx));
            answer.write(b"abcdef").await.map_err(|err| err.to_string())?;
            let _ = started_tx.send(());
            std::future::pending::<Result<(), String>>().await
        },
        utf8,
    ));
    let started = tokio::select! {
        _ = &mut future => false,
        started = started_rx => started.is_ok(),
    };
    assert!(started, "the work is still going on");
    assert_eq!(overflow_files(dir.path()).len(), 1);
    drop(future);
    assert!(dropped_rx.await.is_ok());
    tokio::task::yield_now().await;
    assert!(overflow_files(dir.path()).is_empty());
}

#[tokio::test]
async fn crashing_guest_does_not_affect_sibling_guest() {
    let dir = TempDir::new();
    let (bad, good) = tokio::join!(
        run_guest(
            errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
            |_answer| async move {
                resume_unwind(Box::new("boom"));
            },
            utf8,
        ),
        run_guest(
            errand(dir.path(), Some(Duration::from_secs(5)), Some(16)),
            |mut answer| async move { answer.write(b"still fine").await.map_err(|err| err.to_string()) },
            utf8,
        ),
    );
    assert_eq!(bad, broken("it crashed: boom"));
    assert_eq!(good, Outcome::Ready("still fine".to_owned()));
}
