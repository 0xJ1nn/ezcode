//! A port on this computer. Every user can reach it, so a caller first shows a token from the server's
//! folder, which only the user can read.

use std::io::{self, ErrorKind, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use crate::place::Place;

/// A window's end of the connection.
pub type Stream = std::net::TcpStream;

/// Gives the server a console nobody sees. Without any console, each command it runs would open a window.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Keeps ctrl+c in the terminal away from the server.
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// Makes the folder, closed to everybody else.
pub(crate) fn private_folder(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    if ez_sandbox::win_acl::restrict_to_current_user(dir) {
        return Ok(());
    }
    Err(io::Error::other("cannot restrict the server folder"))
}

/// Connects to the server that runs, if one does.
pub(crate) fn connect(place: &Place) -> io::Result<Stream> {
    let port = std::fs::read_to_string(place.address())?;
    // A server that is starting has made the file and not written it yet.
    let port: u16 = port.trim().parse().map_err(|_| ErrorKind::NotFound)?;
    let token = std::fs::read_to_string(place.token())?;
    let mut stream = Stream::connect(("127.0.0.1", port))?;
    stream.set_nodelay(true)?;
    stream.write_all(format!("{token}\n").as_bytes())?;
    Ok(stream)
}

/// Prepares the command that starts the server.
pub(crate) fn detach(server: &mut Command) {
    server.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    // It outlives the use of this folder, and must not keep a disk from being taken out.
    server.current_dir(std::env::temp_dir());
}
