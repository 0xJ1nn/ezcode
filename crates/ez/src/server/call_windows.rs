//! Reaching the Windows server on loopback, and starting it when it is not there.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::server::Place;
use crate::server::Stream;
use crate::server::wire::{Hello, Welcome, line};

const PATIENCE: Duration = Duration::from_secs(5);
const ANSWER: Duration = Duration::from_secs(2);
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

pub(crate) fn call(place: &Place, program: &Path, hello: &Hello) -> io::Result<(Welcome, BufReader<Stream>)> {
    let since = Instant::now();
    loop {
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

pub(super) fn greet(place: &Place, hello: &Hello) -> io::Result<(Welcome, BufReader<Stream>)> {
    let token = std::fs::read_to_string(place.token_file())?;
    let port = std::fs::read_to_string(place.address_file())?;
    let port: u16 = port
        .trim()
        .parse()
        .map_err(|_| io::Error::other("bad server address"))?;
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(ANSWER))?;
    stream.write_all(token.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.write_all(&line(hello)?)?;
    let mut reader = BufReader::new(stream);
    let welcome = read(&mut reader)?;
    let _ = reader.get_ref().set_read_timeout(None);
    Ok((welcome, reader))
}

pub(super) fn read<T: serde::de::DeserializeOwned>(reader: &mut BufReader<Stream>) -> io::Result<T> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_str(&line)?)
}

fn start(place: &Place, program: &Path) -> io::Result<bool> {
    let log = File::options().create(true).append(true).open(place.log())?;
    let mut server = Command::new(program)
        .args(["server", "run"])
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()?;
    let mut word = String::new();
    if let Some(stdout) = server.stdout.take() {
        BufReader::new(stdout).read_line(&mut word)?;
    }
    if !word.is_empty() {
        std::thread::spawn(move || server.wait());
        return Ok(true);
    }
    let status = server.wait()?;
    if status.success() {
        return Ok(false);
    }
    Err(io::Error::other(format!("the server ended with {status}")))
}
