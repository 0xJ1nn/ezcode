//! ez as a user has it: in a terminal, with a server it starts by itself.

use std::collections::BTreeMap;
use std::fs::Permissions;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::support::{Fallible, Home};

const PATIENCE: Duration = Duration::from_secs(20);

/// A terminal with ez in it.
pub(super) struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    keys: Box<dyn Write + Send>,
    output: Receiver<Vec<u8>>,
    grid: Grid,
    _master: Box<dyn MasterPty + Send>,
}

impl Terminal {
    pub(super) fn open(home: &Home, program: &Path) -> Fallible<Self> {
        Self::open_with(home, program, &[], &[], "scripted")
    }

    pub(super) fn open_with(
        home: &Home,
        program: &Path,
        args: &[&str],
        env: &[(&str, &str)],
        shows: &str,
    ) -> Fallible<Self> {
        let size = PtySize {
            rows: 40,
            cols: 120,
            ..PtySize::default()
        };
        let pair = native_pty_system().openpty(size)?;
        let mut command = CommandBuilder::new(program);
        for arg in args {
            command.arg(arg);
        }
        command.env_clear();
        for (name, value) in home.variables() {
            command.env(name, value);
        }
        for (name, value) in env {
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
        terminal.shows(shows)?;
        Ok(terminal)
    }

    /// Waits until the screen shows this.
    pub(super) fn shows(&mut self, text: &str) -> Fallible {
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

    pub(super) fn send(&mut self, message: &str) -> Fallible {
        self.keys.write_all(message.as_bytes())?;
        self.shows(message)?;
        self.keys.write_all(b"\r")?;
        Ok(())
    }

    pub(super) fn press(&mut self, key: &str) -> Fallible {
        self.keys.write_all(key.as_bytes())?;
        Ok(())
    }

    /// Clicks on the first place that shows this.
    pub(super) fn click(&mut self, text: &str) -> Fallible {
        self.shows(text)?;
        let (row, column) = self.grid.find(text).ok_or("it is gone again")?;
        write!(self.keys, "\u{1b}[<0;{column};{row}M\u{1b}[<0;{column};{row}m")?;
        Ok(())
    }

    /// Closes the terminal with ez still in it.
    pub(super) fn close(mut self) -> Fallible {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }

    /// Sends a signal to ez.
    fn signal(&mut self, name: &str) -> Fallible {
        let pid = self.child.process_id().ok_or("no pid")?;
        let status = std::process::Command::new("/bin/kill")
            .args(["-s", name, &pid.to_string()])
            .status()?;
        if !status.success() {
            return Err(format!("kill -s {name} failed").into());
        }
        Ok(())
    }

    /// Waits for ez to end and returns its status and what the terminal got.
    pub(super) fn finish(mut self) -> Fallible<(portable_pty::ExitStatus, Vec<u8>)> {
        let status = self.child.wait()?;
        let mut bytes = Vec::new();
        loop {
            match self.output.recv_timeout(PATIENCE) {
                Ok(chunk) => bytes.extend(chunk),
                Err(RecvTimeoutError::Disconnected) => return Ok((status, bytes)),
                Err(RecvTimeoutError::Timeout) => return Err("terminal output did not end".into()),
            }
        }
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
        self.rows.values().map(line).collect::<Vec<String>>().join("\n")
    }

    /// The row and column where this begins.
    fn find(&self, text: &str) -> Option<(u16, usize)> {
        let mut rows = self.rows.iter();
        rows.find_map(|(row, cells)| line(cells).find(text).map(|before| (*row, before + 1)))
    }
}

fn line(row: &BTreeMap<u16, char>) -> String {
    (1..=120).map(|column| row.get(&column).unwrap_or(&' ')).collect()
}

pub(super) fn this() -> &'static Path {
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

#[test]
fn what_was_copied_outlives_the_terminal() -> Fallible {
    let home = Home::new("held")?;
    let (tool, group) = (home.root.join("bin/pbcopy"), home.root.join("group"));
    // On X11 the tool stays to hold the clipboard. The end of a terminal ends every program in the group of ez.
    let script = format!(
        "#!/bin/sh\nps -o pgid= -p $$ > '{0}.new'\nmv '{0}.new' '{0}'\n",
        group.display()
    );
    std::fs::write(&tool, script)?;
    std::fs::set_permissions(&tool, Permissions::from_mode(0o755))?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.send("code")?;
    home.model.asked()?.begin("```\nlet copied = 42;\n```\n")?.end("")?;
    terminal.shows("let copied")?;
    terminal.click("copy")?;
    let since = Instant::now();
    while !group.exists() {
        assert!(since.elapsed() < PATIENCE, "nothing was copied");
        std::thread::sleep(Duration::from_millis(5));
    }
    let group: u32 = std::fs::read_to_string(&group)?.trim().parse()?;
    assert_ne!(Some(group), terminal.child.process_id());
    terminal.close()
}

#[test]
fn shift_enter_starts_a_new_line_and_does_not_send() -> Fallible {
    let home = Home::new("shift")?;
    let mut terminal = Terminal::open(&home, this())?;
    terminal.press("first")?;
    terminal.shows("first")?;
    terminal.press("\x1b[13;2u")?;
    terminal.press("second")?;
    terminal.shows("second")?;
    assert!(home.model.asked_nothing(), "Shift+Enter sent the message");
    terminal.press("\r")?;
    let asked = home.model.asked()?;
    assert!(asked.body.contains(r"first\nsecond"), "{}", asked.body);
    let reply = asked.begin("got ")?;
    terminal.shows("got ")?;
    reply.end("it")?;
    terminal.shows("got it")?;
    terminal.close()
}

#[test]
fn signals_restore_the_terminal_and_exit_with_128_plus_their_number() -> Fallible {
    for (name, code, tag) in [("TERM", 143, "sigterm"), ("HUP", 129, "sighup")] {
        let home = Home::new(tag)?;
        let mut terminal = Terminal::open(&home, this())?;
        terminal.signal(name)?;
        let (status, output) = terminal.finish()?;
        assert_eq!(status.signal(), None, "{name}");
        assert_eq!(status.exit_code(), code, "{name}");
        let output = String::from_utf8_lossy(&output);
        for sequence in ["\x1b[?1049l", "\x1b[?2004l", "\x1b[?25h", "\x1b[<1u"] {
            assert!(output.contains(sequence), "{name}: missing {sequence:?} in {output:?}");
        }
        if output.contains("\x1b[?1000h") {
            assert!(output.contains("\x1b[?1000l"), "{name}: mouse capture was left on");
        }
    }
    Ok(())
}
