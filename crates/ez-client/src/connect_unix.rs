//! A socket in the server's folder, which only the user can open.

use std::fs::{DirBuilder, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::process::Command;

use crate::place::Place;

/// A window's end of the connection.
pub type Stream = std::os::unix::net::UnixStream;

/// Makes the folder, closed to everybody else.
pub(crate) fn private_folder(dir: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, Permissions::from_mode(0o700))
}

/// Connects to the server that runs, if one does.
pub(crate) fn connect(place: &Place) -> io::Result<Stream> {
    Stream::connect(place.socket())
}

/// Prepares the command that starts the server.
pub(crate) fn detach(server: &mut Command) {
    // It outlives the use of this folder, and must not keep a disk from being taken out.
    server.current_dir("/");
}
