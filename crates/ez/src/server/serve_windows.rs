//! The server's side of the loopback connection on Windows.

use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use ez_tui::UiUpdate;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch};

use crate::host::{End, Host, Msg, WindowId};
use crate::server::wire::{Hello, News, WIRE, Wants, Welcome, line};
use crate::server::{Place, Program};

/// A server nobody ever connects to ends after this.
const FIRST_CALL: Duration = Duration::from_secs(10);
/// How long the windows get to read what is left once everything has ended.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// Serves until no window is open and nothing is at work. Returns at once when another server runs.
pub(crate) fn run(place: &Place, shelf: std::path::PathBuf) -> Result<()> {
    let lock = File::create(place.lock()).context("cannot open the lock")?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    if let Ok(log) = File::options().write(true).open(place.log()) {
        let _ = log.set_len(0);
    }
    let me = Program::this()?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let _ = std::fs::remove_file(place.address_file());
        let token = new_token();
        std::fs::write(place.token_file(), &token).context("cannot write the server token")?;
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .context("cannot open the server address")?;
        let port = listener.local_addr().context("cannot read the server address")?.port();
        std::fs::write(place.address_file(), port.to_string()).context("cannot write the server address")?;
        // Whoever started this waits for the word. A closed pipe only means that nobody does.
        let _ = writeln!(io::stdout(), "ready");
        let (msgs, inbox) = mpsc::unbounded_channel();
        let (over, ended) = watch::channel(None);
        let door = Door {
            msgs: msgs.clone(),
            ended,
            me,
            windows: Arc::default(),
            token,
        };
        let accepting = tokio::spawn(door.accept(listener));
        let first_call = msgs.clone();
        tokio::spawn(async move {
            tokio::time::sleep(FIRST_CALL).await;
            let _ = first_call.send(Msg::Look);
        });
        let end = Host::new(msgs, Some(shelf)).run(inbox).await;
        accepting.abort();
        let _ = accepting.await;
        let _ = std::fs::remove_file(place.address_file());
        drop(lock);
        let _ = over.send(Some(end));
        let _ = tokio::time::timeout(LAST_WORDS, over.closed()).await;
        Ok(())
    })
}

fn new_token() -> String {
    let state = RandomState::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_nanos());
    format!(
        "{:016x}{:016x}",
        state.hash_one(std::process::id()),
        state.hash_one(now)
    )
}

/// Lets windows in.
#[derive(Clone)]
struct Door {
    msgs: mpsc::UnboundedSender<Msg>,
    ended: watch::Receiver<Option<End>>,
    me: Program,
    windows: Arc<AtomicU64>,
    token: String,
}

impl Door {
    async fn accept(self, listener: TcpListener) {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let door = self.clone();
                    tokio::spawn(async move {
                        // A connection that breaks is a window that closed.
                        let _ = door.greet(stream).await;
                    });
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }

    async fn greet(self, stream: TcpStream) -> io::Result<()> {
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let token = lines.next_line().await?.ok_or(io::ErrorKind::UnexpectedEof)?;
        if token.trim() != self.token {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "wrong token"));
        }
        let hello: Hello = next(&mut lines).await?;
        let newer = hello.wire > WIRE || hello.wire == WIRE && hello.stamp > self.me.stamp;
        if hello.wants == Wants::Window && newer {
            let _ = self.msgs.send(Msg::MakeWay {
                program: hello.program,
                understood: hello.wire == WIRE,
            });
        }
        let welcome = Welcome {
            wire: WIRE,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            pid: std::process::id(),
        };
        write.write_all(&line(&welcome)?).await?;
        match hello.wants {
            Wants::Window if hello.wire == WIRE => self.show(lines, write).await,
            Wants::Status if hello.wire == WIRE => {
                let (reply, status) = oneshot::channel();
                let _ = self.msgs.send(Msg::Status(reply));
                write.write_all(&line(&status.await.unwrap_or_default())?).await
            }
            Wants::Stop => {
                let _ = self.msgs.send(Msg::Stop);
                self.wait().await;
                Ok(())
            }
            Wants::Window | Wants::Status => {
                self.wait().await;
                Ok(())
            }
        }
    }

    async fn wait(mut self) -> Option<End> {
        self.ended.wait_for(Option::is_some).await.ok()?.clone()
    }

    async fn show(self, mut lines: Lines<BufReader<OwnedReadHalf>>, mut write: OwnedWriteHalf) -> io::Result<()> {
        let start = Box::new(next(&mut lines).await?);
        let id: WindowId = self.windows.fetch_add(1, Ordering::Relaxed);
        let (updates, mut news) = mpsc::unbounded_channel();
        let msgs = self.msgs.clone();
        let _ = msgs.send(Msg::Join(id, start, updates));
        let mut ended = false;
        let result = loop {
            tokio::select! {
                update = news.recv(), if !ended => {
                    let sent = match update {
                        Some(update) => write.write_all(&pack(update, &mut news)?).await,
                        None => {
                            ended = true;
                            write.write_all(&farewell(id, self.clone().wait().await)?).await
                        }
                    };
                    if sent.is_err() {
                        break sent;
                    }
                }
                action = next(&mut lines) => match action {
                    Ok(action) => {
                        if let Err(mpsc::error::SendError(Msg::Act(_, action))) = msgs.send(Msg::Act(id, action)) {
                            write.write_all(&line(&News::Late(action))?).await?;
                        }
                    }
                    Err(error) => break Err(error),
                },
            }
        };
        let _ = msgs.send(Msg::Leave(id));
        result
    }
}

fn pack(first: UiUpdate, news: &mut mpsc::UnboundedReceiver<UiUpdate>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut next = Some(first);
    while let Some(update) = next {
        let update = match update {
            UiUpdate::Catalog(_) => News::Catalog,
            other => News::Update(other),
        };
        out.extend(line(&update)?);
        next = news.try_recv().ok();
    }
    Ok(out)
}

fn farewell(id: WindowId, end: Option<End>) -> io::Result<Vec<u8>> {
    let End { next, late } = end.unwrap_or_default();
    let mut out = line(&News::Bye { next })?;
    for (_, action) in late.into_iter().filter(|(window, _)| *window == id) {
        out.extend(line(&News::Late(action))?);
    }
    Ok(out)
}

async fn next<T: DeserializeOwned>(lines: &mut Lines<BufReader<OwnedReadHalf>>) -> io::Result<T> {
    let line = lines.next_line().await?.ok_or(io::ErrorKind::UnexpectedEof)?;
    Ok(serde_json::from_str(&line)?)
}
