//! A socket in the server's folder, which only the user can open.

use std::io;

use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};

use ez_client::Place;

use crate::error::ServeError;

/// What a caller sends to the server, a line at a time.
pub(super) type Incoming = Lines<BufReader<OwnedReadHalf>>;
/// What the server sends to a caller.
pub(super) type Outgoing = OwnedWriteHalf;

/// Where the server waits for callers.
pub(super) struct Listener(UnixListener);

impl Listener {
    pub(super) fn open(place: &Place) -> Result<Self, ServeError> {
        let listener = UnixListener::bind(place.socket()).map_err(ServeError::at("cannot open the socket"))?;
        Ok(Self(listener))
    }

    pub(super) async fn accept(&self) -> io::Result<Caller> {
        let (stream, _) = self.0.accept().await?;
        Ok(Caller(stream))
    }
}

/// Somebody who connected. The folder let only the user in.
pub(super) struct Caller(UnixStream);

impl Caller {
    pub(super) async fn enter(self) -> io::Result<(Incoming, Outgoing)> {
        let (read, write) = self.0.into_split();
        Ok((BufReader::new(read).lines(), write))
    }
}

/// Takes away the way to reach the server.
pub(super) fn close(place: &Place) {
    let _ = std::fs::remove_file(place.socket());
}

/// Takes the server out of the terminal's session, so closing the terminal does not end it.
pub(super) fn leave_terminal() {
    let _ = rustix::process::setsid();
}
