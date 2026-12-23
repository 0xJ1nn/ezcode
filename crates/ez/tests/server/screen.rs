//! ez as a user has it: in a terminal, with a server it starts by itself.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::support::{Fallible, Home};

const PATIENCE: Duration = Duration::from_secs(20);

/// A terminal with ez in it.
struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    keys: Box<dyn Write + Send>,
    output: Receiver<Vec<u8>>,
    grid: Grid,
    _master: Box<dyn MasterPty + Send>,
}

impl Terminal {
    fn open(home: &Home, program: &Path) -> Fallible<Self> {
        let size = PtySize {
            rows: 40,
            cols: 120,
            ..PtySize::default()
        };
        let pair = native_pty_system().openpty(size)?;
        let mut command = CommandBuilder::new(program);
        command.env_clear();
        for (name, value) in home.variables() {
            command.env(name, value);
        }
        command.cwd(home.work());
        let child = pair.slave.spawn_command(command)?;
        let mut reader = pair.master.try_clone_reader()?;
        let (sender, output) = channel();
        std::thread::spawn(move || {
            let mut buffer = [0; 8192];
            while let Ok(read @ 1..) = reader.read(&mut buffer) {
                if sender.send(buffer[..read].to_vec()).is_err() {
                    return;
                }
            }
        });
        let mut terminal = Self {
            child,
            keys: pair.master.take_writer()?,
            output,
            grid: Grid::default(),
            _master: pair.master,
        };
        // Keys pressed before ez has the terminal are changed on their way.
        terminal.shows("scripted")?;
        Ok(terminal)
    }

    /// Waits until the screen shows this.
    fn shows(&mut self, text: &str) -> Fallible {
        let until = Instant::now() + PATIENCE;
        while !self.grid.text().contains(text) {
            let more = self
                .output
                .recv_timeout(until.saturating_duration_since(Instant::now()));
            let more = more.map_err(|_| format!("no `{text}` in:\n{}", self.grid.text()))?;
            more.into_iter().for_each(|byte| self.grid.take(byte));
        }
        Ok(())
    }

    fn send(&mut self, message: &str) -> Fallible {
        self.keys.write_all(message.as_bytes())?;
        self.shows(message)?;
        self.keys.write_all(b"\r")?;
        Ok(())
    }

    /// Closes the terminal with ez still in it.
    fn close(mut self) -> Fallible {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}

/// What a terminal of this size shows after these bytes: text, and jumps of the cursor.
#[derive(Default)]
struct Grid {
    rows: BTreeMap<u16, BTreeMap<u16, char>>,
    at: (u16, u16),
    /// A sequence that has not ended yet.
    sequence: Option<String>,
}

impl Grid {
    fn take(&mut self, byte: u8) {
        let ch = match byte {
            ..0x80 => char::from(byte),
            // The rest of a character, which may come with the next read.
            0x80..0xc0 => return,
            0xc0.. => '?',
        };
        let Some(mut sequence) = self.sequence.take() else {
            if ch == '\u{1b}' {
                self.sequence = Some(String::new());
            } else if ch == '\r' {
                self.at.1 = 1;
            } else if ch == '\n' {
                self.at.0 += 1;
            } else if !ch.is_control() {
                self.rows.entry(self.at.0).or_default().insert(self.at.1, ch);
                self.at.1 += 1;
            }
            return;
        };
        let ends = match sequence.chars().next() {
            Some('[') => ch.is_ascii_alphabetic(),
            Some(']') => ch == '\u{7}' || ch == '\\',
            _ => !matches!(ch, '[' | ']'),
        };
        sequence.push(ch);
        if !ends {
            self.sequence = Some(sequence);
        } else if let Some(place) = sequence.strip_prefix('[').and_then(|rest| rest.strip_suffix('H')) {
            let (row, column) = place.split_once(';').unwrap_or(("1", "1"));
            self.at = (row.parse().unwrap_or(1), column.parse().unwrap_or(1));
        } else if sequence == "[2J" {
            self.rows.clear();
        }
    }

    fn text(&self) -> String {
        let row = |row: &BTreeMap<u16, char>| (1..=120).map(|column| row.get(&column).unwrap_or(&' ')).collect();
        self.rows.values().map(row).collect::<Vec<String>>().join("\n")
    }
}

fn this() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_ez"))
}

#[test]
fn closing_the_terminal_does_not_end_the_work() -> Fallible {
    let home = Home::new("term")?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("count")?;
    let reply = home.model.asked()?.begin("reading ")?;
    terminal.shows("reading")?;
    terminal.close()?;

    let mut terminal = Terminal::open(&home, this())?;
    terminal.shows("reading")?;
    terminal.send("/quit")?;
    terminal.shows("1 session is still running.")?;
    terminal.keys.write_all(b"\r")?;
    terminal.shows("stop them ez server stop")?;
    terminal.child.wait()?;

    let mut terminal = Terminal::open(&home, this())?;
    terminal.shows("reading")?;
    reply.end("seven")?;
    terminal.shows("seven")?;
    terminal.close()
}

#[test]
fn stop_and_quit_ends_the_work() -> Fallible {
    let home = Home::new("stopquit")?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("count")?;
    let _reply = home.model.asked()?.begin("reading ")?;
    terminal.shows("reading")?;
    terminal.send("and then this")?;
    terminal.shows("sent when the turn ends")?;
    terminal.send("/quit")?;
    terminal.shows("quit ez?")?;
    terminal.keys.write_all(b"\x1b[B\r")?;
    terminal.child.wait()?;
    home.stopped()?;
    assert!(home.model.asked_nothing());

    let mut terminal = Terminal::open(&home, this())?;
    terminal.shows("all sessions")?;
    terminal.shows("count")?;
    terminal.keys.write_all(b"\r")?;
    terminal.shows("and then this")?;
    assert!(home.model.asked_nothing());
    terminal.close()
}

#[test]
fn a_window_goes_on_after_its_server_was_killed() -> Fallible {
    let home = Home::new("kill")?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("count")?;
    let _reply = home.model.asked()?.begin("reading ")?;
    terminal.shows("reading")?;
    let status = home.run(&["server"])?;
    let pid = status.split_once("pid ").and_then(|(_, rest)| rest.lines().next());
    std::process::Command::new("/bin/kill")
        .args(["-9", pid.ok_or("no pid")?])
        .status()?;
    terminal.shows("cut off")?;
    terminal.send("r")?;
    home.model.asked()?.begin("all ")?.end("seven")?;
    terminal.shows("seven")?;
    terminal.close()
}

#[test]
fn an_update_reaches_a_window_that_is_open() -> Fallible {
    let home = Home::new("update")?;
    let mut old = Terminal::open(&home, this())?;
    old.send("count")?;
    home.model.asked()?.begin("just ")?.end("one")?;
    old.shows("one")?;
    let before = home.run(&["server"])?;

    // A copy is the same program, written later.
    let newer = home.root.join("ez");
    std::fs::copy(this(), &newer)?;
    std::fs::File::options()
        .write(true)
        .open(&newer)?
        .set_modified(std::time::SystemTime::now())?;
    let new = Terminal::open(&home, &newer)?;
    old.send("again")?;
    home.model.asked()?.begin("now ")?.end("two")?;
    old.shows("two")?;
    let after = home.run(&["server"])?;
    assert_ne!(before.lines().next(), after.lines().next());
    old.close()?;
    new.close()
}

#[test]
fn ez_works_without_a_server_too() -> Fallible {
    let home = Home::new("none")?;
    std::fs::create_dir_all(home.root.join("state/ezcode"))?;
    std::fs::write(home.root.join("state/ezcode/server"), "")?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("count")?;
    home.model.asked()?.begin("all ")?.end("seven")?;
    terminal.shows("seven")?;
    terminal.close()
}
