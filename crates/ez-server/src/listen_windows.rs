//! A port on this computer. Every user can reach it, so a caller first shows a token from the server's
//! folder, which only the user can read.

use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind};

use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};

use ez_client::Place;

use crate::error::ServeError;

/// What a caller sends to the server, a line at a time.
pub(super) type Incoming = Lines<BufReader<OwnedReadHalf>>;
/// What the server sends to a caller.
pub(super) type Outgoing = OwnedWriteHalf;

/// Where the server waits for callers.
pub(super) struct Listener {
    listener: TcpListener,
    token: String,
}

impl Listener {
    pub(super) fn open(place: &Place) -> Result<Self, ServeError> {
        let listener =
            std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(ServeError::at("cannot open the server address"))?;
        listener
            .set_nonblocking(true)
            .map_err(ServeError::at("cannot open the server address"))?;
        let port = listener
            .local_addr()
            .map_err(ServeError::at("cannot read the server address"))?
            .port();
        let token = new_token();
        std::fs::write(place.token(), &token).map_err(ServeError::at("cannot write the server token"))?;
        std::fs::write(place.address(), port.to_string()).map_err(ServeError::at("cannot write the server address"))?;
        let listener = TcpListener::from_std(listener).map_err(ServeError::at("cannot open the server address"))?;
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
    let _ = std::fs::remove_file(place.address());
}

/// Nothing to do: the server started with a console of its own.
pub(super) fn leave_terminal() {}

/// A token nobody can guess: the system's random numbers seed each hasher.
fn new_token() -> String {
    let half = || RandomState::new().hash_one(std::process::id());
    format!("{:016x}{:016x}", half(), half())
}
