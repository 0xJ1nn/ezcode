//! A throwaway place to try a way out in.

use std::path::PathBuf;
use std::process::Command;

use ez_sandbox::{Fence, Fenced};

/// Whether there is a sandbox here. On Linux it works through a program of ours.
pub(crate) fn is_available() -> bool {
    #[cfg(target_os = "linux")]
    ez_sandbox::set_helper(HELPER.into());
    ez_sandbox::is_available()
}

#[cfg(target_os = "linux")]
pub(crate) const HELPER: &str = env!("CARGO_BIN_EXE_ez-test-fence");

/// A folder with `project` in it, a repository, and `user`, a home folder, and `beside.txt` next to that.
pub(crate) struct Place(pub(crate) PathBuf);

impl Place {
    pub(crate) fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ez-fence-{name}-{}", std::process::id()));
        let place = Self(path);
        for (file, text) in [
            ("beside.txt", "mine"),
            ("temporary/a.txt", "a"),
            ("user/.ssh/id_test", "secret"),
            ("user/.claude/token", "secret"),
            ("user/.claude/skills/a/run.sh", "echo skill"),
            ("project/keys/live.txt", "secret"),
            ("project/.env", "KEY=secret"),
            ("project/api/.env", "KEY=secret"),
            ("project/a/b/closed.txt", "secret"),
        ] {
            let file = place.0.join(file);
            assert!(file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()));
            assert!(std::fs::write(file, text).is_ok());
        }
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
        ] {
            let done = Command::new("git").args(args).current_dir(place.root()).status();
            assert!(done.is_ok_and(|status| status.success()));
        }
        place
    }

    pub(crate) fn root(&self) -> PathBuf {
        self.0.join("project")
    }

    /// Runs a line in the sandbox and gives back whether it worked and what it printed.
    pub(crate) fn run(&self, line: &str) -> (bool, String) {
        self.run_with(&self.fence(), line)
    }

    pub(crate) fn fence(&self) -> Fence {
        Fence {
            root: self.root(),
            home: self.0.join("user"),
            readable: vec![self.0.join("user/.claude/skills")],
            temporary: vec![self.0.join("temporary")],
            secrets: Vec::new(),
            copies: Vec::new(),
            allowed: Vec::new(),
            denied: ["keys/*", ".env", "*/.env", "a/*/closed.txt"]
                .map(str::to_owned)
                .to_vec(),
            proxy: None,
        }
    }

    /// Runs a line with a fence of its own and gives back whether it worked and what it printed.
    pub(crate) fn run_with(&self, fence: &Fence, line: &str) -> (bool, String) {
        self.start(fence.wrap("/bin/sh", &["-c".to_owned(), line.to_owned()]))
    }

    /// Runs a command that is ready to start.
    pub(crate) fn start(&self, fenced: Option<Fenced>) -> (bool, String) {
        assert!(fenced.is_some());
        let Some(fenced) = fenced else {
            return (false, String::new());
        };
        let output = Command::new(&fenced.program)
            .args(&fenced.args)
            .envs(fenced.env)
            .env("HOME", self.0.join("user"))
            .current_dir(self.root())
            .output();
        assert!(output.is_ok(), "{output:?}");
        output.map_or_else(
            |_| (false, String::new()),
            |output| {
                let text = [output.stdout, output.stderr].concat();
                (output.status.success(), String::from_utf8_lossy(&text).into_owned())
            },
        )
    }

    pub(crate) fn refuses(&self, lines: &[&str]) {
        for line in lines {
            let (worked, text) = self.run(line);
            assert!(!worked, "{line}\n{text}");
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
