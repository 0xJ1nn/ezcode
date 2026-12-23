//! A program in a pseudo-terminal, and when it drew what.

use std::io::{Read, Write};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// What `ez` writes after each frame.
const FRAME_END: &[u8] = b"\x1b[?2026l";
const PATIENCE: Duration = Duration::from_secs(20);

pub(crate) struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    keys: Box<dyn Write + Send>,
    output: Receiver<(Instant, Vec<u8>)>,
    seen: Vec<u8>,
    started: Instant,
    _master: Box<dyn MasterPty + Send>,
}

impl Terminal {
    pub(crate) fn open(command: CommandBuilder) -> Result<Self> {
        let size = PtySize {
            rows: 40,
            cols: 120,
            ..PtySize::default()
        };
        let pair = native_pty_system().openpty(size)?;
        let mut reader = pair.master.try_clone_reader()?;
        let (sender, output) = channel();
        std::thread::spawn(move || {
            let mut buffer = [0; 65536];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                if sender.send((Instant::now(), buffer[..read].to_vec())).is_err() {
                    return;
                }
            }
        });
        let keys = pair.master.take_writer()?;
        let started = Instant::now();
        Ok(Self {
            child: pair.slave.spawn_command(command)?,
            keys,
            output,
            seen: Vec::new(),
            started,
            _master: pair.master,
        })
    }

    pub(crate) fn pid(&self) -> Result<u32> {
        self.child.process_id().context("the program has ended")
    }

    /// The time from the start of the program to the end of its first frame.
    pub(crate) fn first_frame(&mut self) -> Result<Duration> {
        Ok(self.frame_with("")?.duration_since(self.started))
    }

    /// The time from this key to the end of the frame that shows it.
    pub(crate) fn press(&mut self, key: &str) -> Result<Duration> {
        while self.output.try_recv().is_ok() {}
        self.seen.clear();
        let pressed = Instant::now();
        self.keys.write_all(key.as_bytes())?;
        Ok(self.frame_with(key)?.duration_since(pressed))
    }

    /// Waits for a frame that writes this text, and says when it ended.
    pub(crate) fn frame_with(&mut self, text: &str) -> Result<Instant> {
        let until = Instant::now() + PATIENCE;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (at, bytes) = self
                .output
                .recv_timeout(left)
                .map_err(|_| anyhow!("no frame with `{text}` came"))?;
            self.seen.extend(bytes);
            let start = find(&self.seen, text.as_bytes());
            if let Some(end) = start.and_then(|start| Some(start + find(&self.seen[start..], FRAME_END)?)) {
                self.seen.drain(..end + FRAME_END.len());
                return Ok(at);
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    if wanted.is_empty() {
        return Some(0);
    }
    bytes.windows(wanted.len()).position(|part| part == wanted)
}
