//! Runs one piece of guest work in its own task with a silence limit and bounded memory.

use std::any::Any;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::fs::{self, File, OpenOptions};
use tokio::io::AsyncWriteExt;
use tokio::task::{JoinError, JoinSet};
use tokio::time::{Instant, timeout_at};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

/// What a guest is asked to do, and how much room it gets.
#[derive(Debug, Clone)]
pub struct Errand {
    /// How long it may give no sign of life. `None` waits as long as it takes.
    pub silence: Option<Duration>,
    /// How many bytes of the answer stay in memory. `None` keeps all.
    pub size: Option<usize>,
    /// The folder for an answer that is larger.
    pub overflow: PathBuf,
}

/// How one run of guest work ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<T> {
    /// The work finished, fit in memory, and passed checking.
    Ready(T),
    /// It gave no sign of life for this long and was ended.
    Late {
        /// The silence limit that was reached.
        after: Duration,
    },
    /// It sent more than fits. The whole answer is in the file.
    TooBig {
        /// The first `size` bytes of the answer.
        beginning: Vec<u8>,
        /// The file holding the whole answer.
        kept: PathBuf,
    },
    /// It crashed, failed or sent something that does not fit.
    Broken {
        /// Why it ended this way, without the guest's name.
        reason: String,
    },
}

/// Where guest work writes its answer and reports that it is still running.
pub struct Answer {
    shared: Arc<Mutex<Shared>>,
    size: Option<usize>,
    overflow: PathBuf,
    file: Option<File>,
    failed: bool,
}

struct Shared {
    bytes: Vec<u8>,
    kept: Option<KeptFile>,
    write_error: Option<String>,
    heard: Instant,
}

/// Deletes its file unless the caller got it, so a guest stopped half way leaves nothing behind.
struct KeptFile(Option<PathBuf>);

impl Drop for KeptFile {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

type Joined = Option<Result<Result<(), String>, JoinError>>;

impl Answer {
    /// Appends bytes to the answer and restarts the silence clock.
    pub async fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.alive();
        if self.failed {
            return Err(io::Error::other("overflow file can no longer be written"));
        }
        if bytes.is_empty() {
            return Ok(());
        }
        if let Some(file) = self.file.as_mut() {
            if let Err(err) = write_chunks(file, &[], bytes).await {
                return Err(self.fail("could not write overflow file", err));
            }
            self.alive();
            return Ok(());
        }
        let (mut beginning, limit) = {
            let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(limit) = self.size else {
                shared.bytes.extend_from_slice(bytes);
                return Ok(());
            };
            if limit.saturating_sub(shared.bytes.len()) >= bytes.len() {
                shared.bytes.extend_from_slice(bytes);
                return Ok(());
            }
            (std::mem::take(&mut shared.bytes), limit)
        };
        let mut file = self.open_overflow().await?;
        if let Err(err) = write_chunks(&mut file, &beginning, bytes).await {
            return Err(self.fail("could not write overflow file", err));
        }
        let room = limit.saturating_sub(beginning.len());
        beginning.extend_from_slice(&bytes[..bytes.len().min(room)]);
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).bytes = beginning;
        self.file = Some(file);
        self.alive();
        Ok(())
    }

    /// Reports progress without sending bytes, restarting the silence clock.
    pub fn alive(&self) {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner).heard = Instant::now();
    }

    async fn open_overflow(&mut self) -> io::Result<File> {
        if let Err(err) = fs::create_dir_all(&self.overflow).await {
            return Err(self.fail("could not create overflow folder", err));
        }
        let pid = std::process::id();
        let mut own = OpenOptions::new();
        own.write(true).create_new(true);
        #[cfg(unix)]
        own.mode(0o600);
        loop {
            let name = format!("guest-{pid}-{}.out", NEXT_FILE.fetch_add(1, Ordering::Relaxed));
            let path = self.overflow.join(name);
            match own.open(&path).await {
                Ok(file) => {
                    self.shared.lock().unwrap_or_else(PoisonError::into_inner).kept = Some(KeptFile(Some(path)));
                    return Ok(file);
                }
                // Left by an earlier process with the same number.
                Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
                Err(err) => return Err(self.fail("could not create overflow file", err)),
            }
        }
    }

    fn fail(&mut self, what: &str, err: io::Error) -> io::Error {
        self.failed = true;
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        shared.write_error = Some(format!("{what}: {err}"));
        err
    }
}

/// Runs guest work in a task of its own.
pub async fn run_guest<T, W, F>(errand: Errand, work: W, check: impl FnOnce(&[u8]) -> Result<T, String>) -> Outcome<T>
where
    W: FnOnce(Answer) -> F,
    F: Future<Output = Result<(), String>> + Send + 'static,
{
    let shared = Arc::new(Mutex::new(Shared {
        bytes: Vec::new(),
        kept: None,
        write_error: None,
        heard: Instant::now(),
    }));
    let answer = Answer {
        shared: Arc::clone(&shared),
        size: errand.size,
        overflow: errand.overflow,
        file: None,
        failed: false,
    };
    let future = match catch_unwind(AssertUnwindSafe(|| work(answer))) {
        Ok(future) => future,
        Err(payload) => {
            return Outcome::Broken {
                reason: panic_reason(payload),
            };
        }
    };
    let mut tasks = JoinSet::new();
    tasks.spawn(future);
    let joined = match errand.silence {
        None => tasks.join_next().await,
        Some(limit) => match join_unless_silent(&mut tasks, &shared, limit).await {
            Some(joined) => joined,
            None => {
                // The ended task still holds the answer for a moment, so its file goes here.
                drop(shared.lock().unwrap_or_else(PoisonError::into_inner).kept.take());
                return Outcome::Late { after: limit };
            }
        },
    };
    finish(joined, &shared, check)
}

/// Waits for the work, or gives up with `None` once nothing was heard for `limit`.
async fn join_unless_silent(
    tasks: &mut JoinSet<Result<(), String>>,
    shared: &Mutex<Shared>,
    limit: Duration,
) -> Option<Joined> {
    loop {
        let heard = shared.lock().unwrap_or_else(PoisonError::into_inner).heard;
        let Some(deadline) = heard.checked_add(limit) else {
            return Some(tasks.join_next().await);
        };
        if let Ok(joined) = timeout_at(deadline, tasks.join_next()).await {
            return Some(joined);
        }
        if shared.lock().unwrap_or_else(PoisonError::into_inner).heard == heard {
            return None;
        }
    }
}

fn finish<T>(joined: Joined, shared: &Mutex<Shared>, check: impl FnOnce(&[u8]) -> Result<T, String>) -> Outcome<T> {
    let broken = match joined {
        Some(Ok(Ok(()))) => None,
        Some(Ok(Err(reason))) => Some(reason),
        Some(Err(err)) if err.is_panic() => Some(panic_reason(err.into_panic())),
        Some(Err(_)) | None => Some("it stopped before finishing".to_owned()),
    };
    let (bytes, kept, write_error) = {
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        (
            std::mem::take(&mut shared.bytes),
            shared.kept.take(),
            shared.write_error.take(),
        )
    };
    if let Some(reason) = broken.or(write_error) {
        return Outcome::Broken { reason };
    }
    if let Some(kept) = kept.and_then(|mut file| file.0.take()) {
        return Outcome::TooBig { beginning: bytes, kept };
    }
    match catch_unwind(AssertUnwindSafe(|| check(&bytes))) {
        Ok(Ok(value)) => Outcome::Ready(value),
        Ok(Err(reason)) => Outcome::Broken { reason },
        Err(payload) => Outcome::Broken {
            reason: panic_reason(payload),
        },
    }
}

async fn write_chunks(file: &mut File, first: &[u8], second: &[u8]) -> io::Result<()> {
    if !first.is_empty() {
        file.write_all(first).await?;
    }
    file.write_all(second).await?;
    file.flush().await
}

fn panic_reason(payload: Box<dyn Any + Send>) -> String {
    let detail = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match detail {
        Some(message) => format!("it crashed: {message}"),
        None => "it crashed without a message".to_owned(),
    }
}
