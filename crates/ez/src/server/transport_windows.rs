//! A port on this computer. Every user can reach it, so a caller first shows a token from the server's
//! folder, which only the user can read.

use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

use crate::server::Place;

/// A window's end of the connection.
pub(crate) type Stream = std::net::TcpStream;
/// What a caller sends to the server, a line at a time.
pub(super) type Incoming = Lines<BufReader<OwnedReadHalf>>;
/// What the server sends to a caller.
pub(super) type Outgoing = OwnedWriteHalf;

/// Gives the server a console nobody sees. Without any console, each command it runs would open a window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Keeps ctrl+c in the terminal away from the server.
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

fn token_file(place: &Place) -> PathBuf {
    place.0.join("token")
}

fn port_file(place: &Place) -> PathBuf {
    place.0.join("address")
}

/// Makes the folder, closed to everybody else.
pub(super) fn private_folder(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if ez_sandbox::win_acl::restrict_to_current_user(dir) {
        return Ok(());
    }
    Err(io::Error::other("cannot restrict the server folder"))
}

/// Where the server waits for callers.
pub(super) struct Listener {
    listener: TcpListener,
    token: String,
}

impl Listener {
    pub(super) fn open(place: &Place) -> Result<Self> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).context("cannot open the server address")?;
        listener
            .set_nonblocking(true)
            .context("cannot open the server address")?;
        let port = listener.local_addr().context("cannot read the server address")?.port();
        let token = new_token();
        std::fs::write(token_file(place), &token).context("cannot write the server token")?;
        std::fs::write(port_file(place), port.to_string()).context("cannot write the server address")?;
        let listener = TcpListener::from_std(listener).context("cannot open the server address")?;
        Ok(Self { listener, token })
    }

    pub(super) async fn accept(&self) -> io::Result<Caller> {
        let (stream, _) = self.listener.accept().await?;
        Ok(Caller {
            stream,
            token: self.token.clone(),
        })
    }
}

/// Somebody who connected, and the token they have to show.
pub(super) struct Caller {
    stream: TcpStream,
    token: String,
}

impl Caller {
    pub(super) async fn enter(self) -> io::Result<(Incoming, Outgoing)> {
        let _ = self.stream.set_nodelay(true);
        let (read, write) = self.stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let shown = lines.next_line().await?.ok_or(ErrorKind::UnexpectedEof)?;
        if shown != self.token {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "wrong token"));
        }
        Ok((lines, write))
    }
}

/// Takes away the way to reach the server.
pub(super) fn close(place: &Place) {
    let _ = std::fs::remove_file(port_file(place));
}

/// Connects to the server that runs, if one does.
pub(super) fn connect(place: &Place) -> io::Result<Stream> {
    let port = std::fs::read_to_string(port_file(place))?;
    // A server that is starting has made the file and not written it yet.
    let port: u16 = port.trim().parse().map_err(|_| ErrorKind::NotFound)?;
    let token = std::fs::read_to_string(token_file(place))?;
    let mut stream = Stream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true)?;
    stream.write_all(format!("{token}\n").as_bytes())?;
    Ok(stream)
}

/// Prepares the command that starts the server.
pub(super) fn detach(server: &mut Command) {
    server.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    // It outlives the use of this folder, and must not keep a disk from being taken out.
    server.current_dir(std::env::temp_dir());
}

/// Nothing to do: the server started with a console of its own.
pub(super) fn leave_terminal() {}

/// A token nobody can guess: the system's random numbers seed each hasher.
fn new_token() -> String {
    let half = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", half(), half())
}
