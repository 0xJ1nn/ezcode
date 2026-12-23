//! Reaching the server from another process, and starting it when it is not there.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::server::Place;
use crate::server::wire::{Hello, Welcome, line};

/// How long to try before going on without a server.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long a server gets to answer. One that runs does so at once.
const ANSWER: Duration = Duration::from_secs(2);

/// Reaches the server, and starts `program` as one when there is none.
pub(crate) fn call(place: &Place, program: &Path, hello: &Hello) -> io::Result<(Welcome, BufReader<UnixStream>)> {
    let since = Instant::now();
    loop {
        // Between an ending server and the next there is a moment without one, so one try is not enough.
        let error = match greet(place, hello) {
            Ok(answer) => return Ok(answer),
            Err(error) => error,
        };
        if since.elapsed() > PATIENCE {
            return Err(error);
        }
        if !start(place, program)? {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Greets the server that runs, if one does.
pub(super) fn greet(place: &Place, hello: &Hello) -> io::Result<(Welcome, BufReader<UnixStream>)> {
    let mut stream = UnixStream::connect(place.socket())?;
    stream.set_read_timeout(Some(ANSWER))?;
    stream.write_all(&line(hello)?)?;
    let mut reader = BufReader::new(stream);
    let welcome = read(&mut reader)?;
    // macOS refuses this once the server has closed its end. What it sent can still be read.
    let _ = reader.get_ref().set_read_timeout(None);
    Ok((welcome, reader))
}

/// Reads one value from the server.
pub(super) fn read<T: serde::de::DeserializeOwned>(reader: &mut BufReader<UnixStream>) -> io::Result<T> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_str(&line)?)
}

/// Starts a server and waits until it listens. False when it ended instead, because another one runs.
fn start(place: &Place, program: &Path) -> io::Result<bool> {
    let log = File::options().create(true).append(true).open(place.log())?;
    let mut server = Command::new(program)
        .args(["server", "run"])
        // It outlives this folder's use, and must not keep a disk from being taken out.
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()?;
    let mut word = String::new();
    if let Some(stdout) = server.stdout.take() {
        BufReader::new(stdout).read_line(&mut word)?;
    }
    if !word.is_empty() {
        // Waited for on the side, so that it leaves no dead entry behind while this window is open.
        std::thread::spawn(move || server.wait());
        return Ok(true);
    }
    let status = server.wait()?;
    if status.success() {
        return Ok(false);
    }
    Err(io::Error::other(format!("the server ended with {status}")))
}
