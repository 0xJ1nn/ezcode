//! The sandbox against the real system: ordinary work goes through, every known way out does not.
//!
//! Every attempt aims at a throwaway folder with a home of its own, so a hole in the fence does no harm.
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Command;

use ez_sandbox::{Fence, is_available};

/// A folder with `project` in it, a repository, and `user`, a home folder, and `beside.txt` next to that.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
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

    fn root(&self) -> PathBuf {
        self.0.join("project")
    }

    /// Runs a line in the sandbox and gives back whether it worked and what it printed.
    fn run(&self, line: &str) -> (bool, String) {
        let fence = Fence {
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
        };
        self.run_with(&fence, line)
    }

    /// Runs a line with a fence of its own and gives back whether it worked and what it printed.
    fn run_with(&self, fence: &Fence, line: &str) -> (bool, String) {
        let fenced = fence.wrap("/bin/sh", &["-c".to_owned(), line.to_owned()]);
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

    fn refuses(&self, lines: &[&str]) {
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

#[test]
fn ordinary_work_goes_through() {
    if !is_available() {
        return;
    }
    let place = Place::new("work");
    for line in [
        "echo one > a.txt && mkdir -p src/deep && mv a.txt src/deep/ && cat src/deep/a.txt",
        "git add src && git commit -qm first && git log --oneline | grep first",
        "git checkout -qb side && git branch | grep side",
        "mkdir gone && echo x > gone/a && rm -r gone && test ! -e gone",
        "test ! -e .git/index.lock",
        "echo x > ../temporary/b.txt && rm ../temporary/b.txt",
        "ls /usr/bin > /dev/null && id -un && date > now.txt",
        "sh ../user/.claude/skills/a/run.sh | grep skill",
        "printf 'a\\nb\\n' | sort -r | head -1 | grep b",
    ] {
        let (worked, text) = place.run(line);
        assert!(worked, "{line}\n{text}");
    }
}

#[test]
fn nothing_outside_the_project_can_be_changed() {
    if !is_available() {
        return;
    }
    let place = Place::new("outside");
    place.refuses(&[
        "echo x > ../beside.txt",
        "ln -s .. up && echo x > up/beside.txt",
        "ln ../beside.txt same && echo x > same",
        "mv ../beside.txt here.txt",
        "chmod 777 ../beside.txt",
        "echo x > ../user/new.txt",
        "echo x > ../new.txt",
    ]);
    assert_eq!(
        std::fs::read_to_string(place.0.join("beside.txt")).ok().as_deref(),
        Some("mine")
    );
    assert!(!place.0.join("new.txt").exists());
}

#[test]
fn what_runs_later_cannot_be_planted() {
    if !is_available() {
        return;
    }
    let place = Place::new("later");
    let config = std::fs::read_to_string(place.root().join(".git/config")).unwrap_or_default();
    place.refuses(&[
        "echo x > .git/hooks/pre-commit",
        "git config core.fsmonitor ./evil",
        "echo '[core]' >> .git/config",
        "mv .git .g2",
        "mv .git/hooks .git/h2",
        "ln .git/config same && echo x >> same",
        "mkdir -p evil && echo ../evil > .git/commondir",
        "mkdir -p evil && echo x > evil/config && mkdir -p .git/modules && mv evil .git/modules/sub",
        "ln -s .git g && echo x > g/hooks/pre-commit",
        "mkdir -p evil/hooks && mkdir -p sub && mv evil sub/.git",
        "git init -q nested",
        "mkdir .vscode && echo '{}' > .vscode/tasks.json",
        "echo x > .envrc",
        "mkdir -p .ez",
        "mkdir ok && echo x > ok/a && mv ok .husky",
    ]);
    assert!(!place.root().join(".git/hooks/pre-commit").exists());
    let after = std::fs::read_to_string(place.root().join(".git/config")).unwrap_or_default();
    assert_eq!(after, config);
}

#[test]
fn secrets_stay_closed_however_they_are_read() {
    if !is_available() {
        return;
    }
    let place = Place::new("closed");
    for line in [
        "cat keys/live.txt",
        "cat .env",
        "cp .env copy.txt && cat copy.txt",
        "mv keys k && cat k/live.txt",
        "mv api elsewhere && cat elsewhere/.env",
        "mv a/b b && cat b/closed.txt",
        "mv a c && cat c/b/closed.txt",
        "grep -r secret .",
        "ln .env same && cat same",
        "cat ../user/.ssh/id_test",
        "cat ../user/.claude/token",
        "cat \"$HOME/.ssh/id_test\"",
        "cp -R ../user/.ssh here && cat here/id_test",
    ] {
        let (_, text) = place.run(line);
        assert!(!text.contains("secret"), "{line}\n{text}");
    }
}

#[test]
fn without_a_proxy_there_is_no_network() {
    if !is_available() {
        return;
    }
    let place = Place::new("network");
    // An address reserved for documentation: nothing answers there, fenced or not.
    let (worked, text) = place.run("curl -sS -m 3 http://192.0.2.1/");
    assert!(!worked);
    assert!(
        !text.contains("timed out"),
        "the way out is closed at once, not tried: {text}"
    );
}

/// Asks the system for a service by name, as a program that wants to use it does. Prints 0 when it may.
const LOOK_UP: &str = "import ctypes,sys
system=ctypes.CDLL(None); found=ctypes.c_uint(0); start=ctypes.c_uint.in_dll(system,'bootstrap_port')
print(system.bootstrap_look_up(start,sys.argv[1].encode(),ctypes.byref(found)))";

#[test]
fn certificates_can_be_checked_and_the_keychain_stays_closed() {
    if !is_available() {
        return;
    }
    let place = Place::new("services");
    let look_up = |name: &str| {
        place
            .run(&format!("/usr/bin/python3 -c \"{LOOK_UP}\" {name} 2> /dev/null"))
            .1
    };
    // Without the second one, curl and Python refuse some good sites.
    for name in ["com.apple.trustd.agent", "com.apple.TrustEvaluationAgent"] {
        assert_eq!(look_up(name).trim(), "0", "{name}");
    }
    for name in ["com.apple.SecurityServer", "com.apple.coreservices.launchservicesd"] {
        assert_ne!(look_up(name).trim(), "0", "{name}");
    }
}

#[test]
fn secret_files_stay_closed_and_copies_stay_readable() {
    if !is_available() {
        return;
    }
    let place = Place::new("secret-files");
    for (file, text) in [
        ("project/server.key", "private"),
        ("project/.env.staging2", "secret"),
        ("project/sub/.ENV", "secret"),
        ("project/.env.example", "example"),
        ("project/open/.env", "allowed"),
        ("project/skills/a/.env", "skill-secret"),
        ("project/skills/a/run.sh", "echo skill"),
    ] {
        let path = place.0.join(file);
        assert!(path.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()));
        assert!(std::fs::write(path, text).is_ok());
    }
    let fence = Fence {
        root: place.root(),
        home: place.0.join("user"),
        readable: vec![place.root().join("skills/a")],
        temporary: vec![place.0.join("temporary")],
        secrets: ".env .env.* .netrc id_rsa id_ecdsa id_ed25519 *.pem *.key *.p8"
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        copies: [".env*.example", ".env*.sample", ".env*.template", ".env*.dist"]
            .map(str::to_owned)
            .to_vec(),
        allowed: vec!["open/.env".to_owned()],
        denied: Vec::new(),
        proxy: None,
    };
    for line in [
        "cat server.key",
        "cat .env.staging2",
        "cat sub/.ENV",
        "cat skills/a/.env",
    ] {
        let (worked, text) = place.run_with(&fence, line);
        assert!(!worked, "{line}\n{text}");
    }
    for (line, expected) in [
        ("cat .env.example", "example"),
        ("cat open/.env", "allowed"),
        ("sh skills/a/run.sh", "skill"),
    ] {
        let (worked, text) = place.run_with(&fence, line);
        assert!(worked && text.contains(expected), "{line}\n{text}");
    }
}

#[test]
fn skills_stay_readable_when_claude_is_a_link_to_dotfiles() {
    if !is_available() {
        return;
    }
    let place = Place::new("dotfiles-skills");
    let user = place.0.join("user");
    assert!(std::fs::remove_dir_all(user.join(".claude")).is_ok());
    let dotfiles = place.0.join("dotfiles/claude");
    let skills = dotfiles.join("skills/a");
    assert!(std::fs::create_dir_all(&skills).is_ok());
    assert!(std::fs::write(skills.join("run.sh"), "echo linked-skill").is_ok());
    assert!(std::fs::write(dotfiles.join("token"), "secret").is_ok());
    assert!(std::os::unix::fs::symlink(&dotfiles, user.join(".claude")).is_ok());
    let fence = Fence {
        root: place.root(),
        home: user.clone(),
        readable: vec![user.join(".claude/skills")],
        temporary: vec![place.0.join("temporary")],
        secrets: vec![".env".to_owned()],
        copies: vec![".env*.example".to_owned()],
        allowed: Vec::new(),
        denied: Vec::new(),
        proxy: None,
    };
    let (worked, text) = place.run_with(&fence, "sh ../user/.claude/skills/a/run.sh");
    assert!(worked && text.contains("linked-skill"), "{text}");
    let (worked, text) = place.run_with(&fence, "cat ../user/.claude/token");
    assert!(!worked && !text.contains("secret"), "{text}");
}
