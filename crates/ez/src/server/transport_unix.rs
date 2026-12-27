//! A socket in the server's folder, which only the user can open.

use std::fs::{DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{UnixListener, UnixStream};

use crate::server::Place;

/// A window's end of the connection.
pub(crate) type Stream = std::os::unix::net::UnixStream;
/// What a caller sends to the server, a line at a time.
pub(super) type Incoming = Lines<BufReader<OwnedReadHalf>>;
/// What the server sends to a caller.
pub(super) type Outgoing = OwnedWriteHalf;

fn socket(place: &Place) -> PathBuf {
    place.0.join("socket")
}

/// Makes the folder, closed to everybody else.
pub(super) fn private_folder(dir: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, Permissions::from_mode(0o700))
}

/// Where the server waits for callers.
pub(super) struct Listener(UnixListener);

impl Listener {
    pub(super) fn open(place: &Place) -> Result<Self> {
        let listener = UnixListener::bind(socket(place)).context("cannot open the socket")?;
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
    let _ = std::fs::remove_file(socket(place));
}

/// Connects to the server that runs, if one does.
pub(super) fn connect(place: &Place) -> io::Result<Stream> {
    Stream::connect(socket(place))
}

/// Prepares the command that starts the server.
pub(super) fn detach(server: &mut Command) {
    // It outlives the use of this folder, and must not keep a disk from being taken out.
    server.current_dir("/");
}

/// Takes the server out of the terminal's session, so closing the terminal does not end it.
pub(super) fn leave_terminal() {
    let _ = rustix::process::setsid();
}
