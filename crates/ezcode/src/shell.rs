//! The variables of your terminal, for a window that was not opened from one.
//!
//! The Dock, the Finder and the menus of a desktop start programs with very few variables. Commands of a session
//! would miss the tools that your shell adds to its path, and `ez` the keys that you set there.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

use ez_protocol::Environment;

/// How long your shell has to start. One that waits for an answer would keep the sessions away for good.
const SHELL_WAIT: Duration = Duration::from_secs(10);
/// What stands before and after the variables, since a shell may greet you first.
const EDGE: &str = "--ez-variables--";

/// The shell to ask, when this window has no terminal of its own.
pub fn to_ask(env: &Environment) -> Option<&Path> {
    let has_terminal = env.get("TERM").is_some();
    let shell = env.get("SHELL").filter(|shell| !shell.is_empty());
    shell.filter(|_| cfg!(unix) && !has_terminal).map(Path::new)
}

/// Starts the shell as a terminal would, and takes its variables. `None` when it does not say them in time.
pub fn variables(shell: &Path) -> Option<Environment> {
    let says = format!("printf %s {EDGE}; /usr/bin/env -0; printf %s {EDGE}");
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", &says])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (done, said) = channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let read = out.read_to_end(&mut all);
        // Nobody listens any more when it came too late.
        let _ = done.send(read.map(|_| all));
    });
    let said = said.recv_timeout(SHELL_WAIT);
    // It has ended, unless it was too slow. Either way nothing of it stays behind.
    let _ = child.kill();
    let _ = child.wait();
    parse(&String::from_utf8_lossy(&said.ok()?.ok()?))
}

fn parse(said: &str) -> Option<Environment> {
    let (_, rest) = said.split_once(EDGE)?;
    let (all, _) = rest.rsplit_once(EDGE)?;
    let of_the_shell_itself = ["_", "SHLVL", "PWD", "OLDPWD"];
    let all = all
        .split('\0')
        .filter_map(|line| line.split_once('='))
        .filter(|(name, _)| !of_the_shell_itself.contains(name));
    let all: Vec<_> = all.map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    (!all.is_empty()).then(|| Environment::from(all))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use ez_protocol::Environment;

    use super::{EDGE, parse, to_ask};

    fn env(all: &[(&str, &str)]) -> Environment {
        let all = all
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        Environment::from(all.collect::<Vec<_>>())
    }

    #[test]
    fn a_shell_is_asked_only_without_a_terminal() {
        let shell = ("SHELL", "/bin/zsh");
        // Windows gives every program the same variables.
        let asked = cfg!(unix).then(|| Path::new("/bin/zsh"));
        assert_eq!(to_ask(&env(&[shell])), asked);
        assert_eq!(to_ask(&env(&[shell, ("TERM", "xterm")])), None);
        assert_eq!(to_ask(&env(&[])), None);
    }

    #[test]
    fn a_greeting_is_not_a_variable() -> Result<(), &'static str> {
        let said = format!("Welcome A=1\n{EDGE}PATH=/a:/b\0TEXT=two\nlines=2\0PWD=/\0{EDGE}bye");
        let env = parse(&said).ok_or("nothing was read")?;
        let all: Vec<_> = env.iter().collect();
        assert_eq!(all, [("PATH", "/a:/b"), ("TEXT", "two\nlines=2")]);
        Ok(())
    }

    #[test]
    fn a_shell_that_says_nothing_changes_nothing() {
        assert!(parse("").is_none());
        assert!(parse(EDGE).is_none());
        assert!(parse(&format!("{EDGE}{EDGE}")).is_none());
    }

    #[test]
    #[cfg(unix)]
    fn a_real_shell_answers() -> Result<(), &'static str> {
        let env = super::variables(Path::new("/bin/sh")).ok_or("no answer")?;
        env.get("PATH").map(|_| ()).ok_or("no path")
    }
}
