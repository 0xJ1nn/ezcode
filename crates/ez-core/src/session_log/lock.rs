//! The lock and tail repair every session log write and open shares.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use ez_protocol::parse_event;

use super::{LogError, log_io};

/// Runs `body` under the log lock, or without one when the file system has no locks.
pub(super) fn with_lock<T>(
    file: &mut File,
    path: &Path,
    body: impl FnOnce(&mut File) -> Result<T, LogError>,
) -> Result<T, LogError> {
    match file.lock() {
        Ok(()) => {
            let result = body(file);
            // What was written stays written, also when the file system cannot unlock.
            let _ = file.unlock();
            result
        }
        Err(source) if source.kind() == ErrorKind::Unsupported => body(file),
        Err(source) => Err(log_io(path, source)),
    }
}

/// On Windows a file cannot be read while another `ez` holds its lock. Elsewhere a reader needs no lock.
pub(super) fn wait_for_writer(file: &File) {
    if cfg!(windows) {
        let _ = file.lock_shared();
    }
}

/// Makes the last line of an open log whole: adds its newline when it is an event, or cuts it off.
pub(super) fn repair_tail(file: &mut File, path: &Path) -> Result<(), LogError> {
    let io = |source| log_io(path, source);
    let len = file.metadata().map_err(io)?.len();
    if len == 0 {
        return Ok(());
    }
    // Nearly every line is whole, so its end is looked at before anything else is read.
    let mut end = [0_u8];
    file.seek(SeekFrom::Start(len - 1)).map_err(io)?;
    file.read_exact(&mut end).map_err(io)?;
    if end == *b"\n" {
        return Ok(());
    }
    let mut start = len;
    // Each step back reads twice as much, so a very long line is not copied over and over.
    let mut step = 8192;
    let mut line = Vec::new();
    loop {
        let take = start.min(step);
        step *= 2;
        start -= take;
        let mut chunk = vec![0_u8; take as usize];
        file.seek(SeekFrom::Start(start)).map_err(io)?;
        file.read_exact(&mut chunk).map_err(io)?;
        if let Some(at) = chunk.iter().rposition(|&byte| byte == b'\n') {
            let mut tail = chunk.split_off(at + 1);
            tail.extend(line);
            line = tail;
            start += at as u64 + 1;
            break;
        }
        chunk.extend(line);
        line = chunk;
        if start == 0 {
            break;
        }
    }
    let whole = std::str::from_utf8(&line).is_ok_and(|text| parse_event(text.trim()).is_ok());
    if whole {
        file.seek(SeekFrom::End(0)).map_err(io)?;
        return file.write_all(b"\n").map_err(io);
    }
    file.set_len(start).map_err(io)
}
