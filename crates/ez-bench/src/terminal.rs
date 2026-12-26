//! A program in a pseudo-terminal, and when it drew what.

#[cfg(unix)]
use std::fs::File;
use std::io::{Read, Write};
#[cfg(unix)]
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

#[cfg(unix)]
use anyhow::ensure;
use anyhow::{Context, Result, anyhow};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// What `ez` writes after each frame.
const FRAME_END: &[u8] = b"\x1b[?2026l";
const PATIENCE: Duration = Duration::from_secs(20);
const TYPING: Duration = Duration::from_millis(5);
/// What a program may ask a terminal, and what a terminal answers. Some wait for it before they draw.
const QUESTIONS: [(&[u8], &[u8]); 5] = [
    (b"\x1b[6n", b"\x1b[1;1R"),
    (b"\x1b[c", b"\x1b[?62;22c"),
    (b"\x1b[?u", b"\x1b[?0u"),
    (b"\x1b]10;?", b"\x1b]10;rgb:f4f4/f4f4/f4f4\x1b\\"),
    (b"\x1b]11;?", b"\x1b]11;rgb:0505/0505/0505\x1b\\"),
];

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
        // Otherwise the terminal itself shows what is typed before the program is ready.
        #[cfg(unix)]
        if let Some(name) = pair.master.tty_name() {
            let quiet = Command::new("stty").arg("-echo").stdin(File::open(name)?).status()?;
            ensure!(quiet.success(), "the terminal keeps showing what is typed");
        }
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

    /// Types a letter over and over from now on, and says how long after the start one is on the screen.
    /// Nothing else may write this letter: not the start screen, nor text the program kept from its last start.
    pub(crate) fn type_until_shown(&mut self, letter: char) -> Result<Duration> {
        let letter = letter.to_string();
        let mut next = self.started;
        let mut asked = [0; QUESTIONS.len()];
        while self.started.elapsed() < PATIENCE {
            if Instant::now() >= next {
                self.keys.write_all(letter.as_bytes())?;
                next = Instant::now() + TYPING;
            }
            let Ok((at, bytes)) = self.output.recv_timeout(next.saturating_duration_since(Instant::now())) else {
                continue;
            };
            self.seen.extend(bytes);
            if find(&self.seen, letter.as_bytes()).is_some() {
                return Ok(at.duration_since(self.started));
            }
            for ((question, answer), answered) in QUESTIONS.iter().zip(&mut asked) {
                let times = self
                    .seen
                    .windows(question.len())
                    .filter(|part| part == question)
                    .count();
                for _ in *answered..times {
                    self.keys.write_all(answer)?;
                }
                *answered = times;
            }
        }
        Err(anyhow!(
            "nothing typed was on the screen after {} s",
            PATIENCE.as_secs()
        ))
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
