//! The conversation with the browser: messages that end with a zero byte, over two pipes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

/// What went wrong between the driver and the browser, in words a person can act on.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum BrowserError {
    /// The browser said no, or what was asked cannot be done.
    #[error("{0}")]
    Refused(String),
    /// The page did not answer in the time the user set.
    #[error(
        "the page gave no sign of life for {0} seconds, so its tab was closed; start the driver with --time to wait \
         longer, 0 waits for ever"
    )]
    Late(u64),
    /// The browser has ended.
    #[error("the browser closed; the next call starts a new one")]
    Closed,
}

/// Something that happened in the browser by itself.
#[derive(Debug)]
pub(crate) struct Happening {
    /// The tab or frame, empty for the browser as a whole.
    pub(crate) session: String,
    pub(crate) name: String,
    pub(crate) about: Value,
}

/// A command nobody waits for.
pub(crate) type Command = (String, &'static str, Value);

type Answer = Result<Value, String>;
type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

/// Sends commands to the browser and gives each its answer.
#[derive(Debug)]
pub(crate) struct Pipe {
    lines: mpsc::UnboundedSender<Vec<u8>>,
    next: Arc<AtomicU64>,
    waiting: Waiting,
    /// How long a page may take for one answer. For ever when there is none.
    time: Option<Duration>,
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pipe {
    /// Talks over these two pipes. `hear` gets what happens by itself, also while a command waits, and answers with
    /// commands to send.
    pub(crate) fn new(
        input: impl AsyncWrite + Unpin + Send + 'static,
        output: impl AsyncRead + Unpin + Send + 'static,
        time: Option<Duration>,
        hear: impl Fn(Happening) -> Vec<Command> + Send + 'static,
    ) -> Self {
        let (lines, sent) = mpsc::unbounded_channel();
        let pipe = Self {
            lines,
            next: Arc::new(AtomicU64::new(1)),
            waiting: Waiting::default(),
            time,
        };
        tokio::spawn(write(input, sent));
        let (lines, next, waiting) = (
            pipe.lines.downgrade(),
            Arc::clone(&pipe.next),
            Arc::clone(&pipe.waiting),
        );
        tokio::spawn(async move {
            let mut output = BufReader::new(output);
            let mut message = Vec::new();
            while matches!(output.read_until(0, &mut message).await, Ok(read) if read > 0) {
                message.pop();
                let parsed = serde_json::from_slice::<Value>(&message);
                message.clear();
                let Ok(mut parsed) = parsed else {
                    continue;
                };
                if let Some(id) = parsed["id"].as_u64() {
                    if let Some(asker) = lock(&waiting).remove(&id) {
                        // Nobody listens any more when the call was given up.
                        let _ = asker.send(answer(parsed));
                    }
                    continue;
                }
                let happening = Happening {
                    session: text(&parsed["sessionId"]),
                    name: text(&parsed["method"]),
                    about: parsed["params"].take(),
                };
                let Some(lines) = lines.upgrade() else {
                    break;
                };
                for (session, method, params) in hear(happening) {
                    let id = next.fetch_add(1, Ordering::Relaxed);
                    let _ = lines.send(line(id, &session, method, &params));
                }
            }
            // Everyone who still waits learns that the browser is gone.
            lock(&waiting).clear();
        });
        pipe
    }

    /// Sends one command and waits for its answer. An empty session means the browser as a whole.
    pub(crate) async fn call(&self, session: &str, method: &str, params: Value) -> Result<Value, BrowserError> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (asker, answer) = oneshot::channel();
        lock(&self.waiting).insert(id, asker);
        if self.lines.send(line(id, session, method, &params)).is_err() {
            return Err(BrowserError::Closed);
        }
        let answer = match self.time {
            Some(time) => match tokio::time::timeout(time, answer).await {
                Ok(answer) => answer,
                Err(_) => {
                    lock(&self.waiting).remove(&id);
                    return Err(BrowserError::Late(time.as_secs()));
                }
            },
            None => answer.await,
        };
        match answer {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(why)) => Err(BrowserError::Refused(why)),
            Err(_) => Err(BrowserError::Closed),
        }
    }
}

async fn write(mut input: impl AsyncWrite + Unpin, mut sent: mpsc::UnboundedReceiver<Vec<u8>>) {
    while let Some(line) = sent.recv().await {
        if input.write_all(&line).await.is_err() || input.flush().await.is_err() {
            break;
        }
    }
}

fn line(id: u64, session: &str, method: &str, params: &Value) -> Vec<u8> {
    let mut message = json!({ "id": id, "method": method, "params": params });
    if !session.is_empty() {
        message["sessionId"] = json!(session);
    }
    let mut line = message.to_string().into_bytes();
    line.push(0);
    line
}

fn answer(mut message: Value) -> Answer {
    if let Some(error) = message.get("error") {
        return Err(error["message"].as_str().unwrap_or("no reason given").to_owned());
    }
    Ok(message["result"].take())
}

pub(crate) fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}
