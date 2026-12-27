//! The tools in the race, each with a home folder of its own in which its setup is finished.

use std::collections::BTreeSet;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use portable_pty::CommandBuilder;
use serde_json::json;

use crate::which;

/// Nothing listens here, so no tool reaches a model.
const NOWHERE: &str = "http://127.0.0.1:9";
/// Its usual port may belong to a server the user has open.
const OPENCODE_PORT: &str = "49871";

pub(crate) struct Contender {
    pub(crate) name: &'static str,
    /// Whether its background server is stopped before each start.
    pub(crate) alone: bool,
    program: PathBuf,
    root: PathBuf,
}

impl Contender {
    /// Prepares a tool in a folder below `all`. `None` when it is not installed.
    pub(crate) fn new(name: &'static str, program: &str, alone: bool, all: &Path) -> Result<Option<Self>> {
        let Some(program) = which(program) else {
            return Ok(None);
        };
        let root = all.join(if alone {
            format!("{name}-alone")
        } else {
            name.to_owned()
        });
        for folder in ["home", "work", "tmp"] {
            std::fs::create_dir_all(root.join(folder))?;
        }
        let contender = Self {
            name,
            alone,
            program: std::path::absolute(program)?,
            root: root.canonicalize()?,
        };
        contender.finish_setup()?;
        Ok(Some(contender))
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn finish_setup(&self) -> Result<()> {
        let write = |file: &str, text: String| -> Result<()> {
            let file = self.home().join(file);
            std::fs::create_dir_all(file.parent().context("a file has a folder")?)?;
            Ok(std::fs::write(file, text)?)
        };
        let work = self.root.join("work").display().to_string();
        match self.name {
            "ez" => write(
                ".config/ezcode/config.jsonc",
                json!({"onboarded": true, "provider": "lab", "model": "lab-1", "base_url": format!("{NOWHERE}/v1")})
                    .to_string(),
            ),
            "opencode" => {
                let provider = json!({
                    "name": "lab",
                    "package": "@opencode/ai/providers/openai-compatible",
                    "settings": {"baseURL": format!("{NOWHERE}/v1"), "apiKey": "none"},
                    "models": {"lab-1": {"name": "lab-1"}},
                });
                let config = json!({
                    "$schema": "https://opencode.ai/config.json", "autoupdate": false,
                    "model": "lab/lab-1", "small_model": "lab/lab-1", "providers": {"lab": provider},
                });
                write(".config/opencode/opencode.json", config.to_string())?;
                let mut set = Command::new(&self.program);
                set.args(["service", "set", "port", OPENCODE_PORT]);
                let said = set.env_clear().envs(self.variables()).output()?;
                ensure!(said.status.success(), "opencode did not take a port for its server");
                Ok(())
            }
            "claude" => {
                let trusted = json!({work: {"hasTrustDialogAccepted": true}});
                let config = json!({"hasCompletedOnboarding": true, "theme": "dark", "projects": trusted});
                write(".claude.json", config.to_string())
            }
            "codex" => write(
                ".codex/config.toml",
                format!(
                    "model = \"lab-1\"\nmodel_provider = \"lab\"\ncheck_for_update_on_startup = false\n\n\
                     [model_providers.lab]\nname = \"lab\"\nbase_url = \"{NOWHERE}/v1\"\nwire_api = \"responses\"\n\n\
                     [projects.{work:?}]\ntrust_level = \"trusted\"\n"
                ),
            ),
            "omp" => write(
                ".omp/agent/config.yml",
                "update:\n  auto: false\nsetupVersion: 3\n".to_owned(),
            ),
            _ => Ok(()),
        }
    }

    fn variables(&self) -> Vec<(&'static str, String)> {
        let at = |folder: &str| self.root.join(folder).display().to_string();
        let mut variables = vec![
            ("HOME", at("home")),
            ("TMPDIR", at("tmp")),
            ("PATH", std::env::var("PATH").unwrap_or_default()),
            ("LANG", "en_US.UTF-8".to_owned()),
            ("TERM", "xterm-256color".to_owned()),
            ("COLORTERM", "truecolor".to_owned()),
        ];
        match self.name {
            "claude" => variables.extend([
                ("ANTHROPIC_AUTH_TOKEN", "none".to_owned()),
                ("ANTHROPIC_BASE_URL", NOWHERE.to_owned()),
                ("DISABLE_AUTOUPDATER", "1".to_owned()),
            ]),
            "omp" | "pi" => variables.push(("ANTHROPIC_API_KEY", "none".to_owned())),
            _ => {}
        }
        variables
    }

    pub(crate) fn command(&self) -> CommandBuilder {
        let mut command = CommandBuilder::new(&self.program);
        command.env_clear();
        for (name, value) in self.variables() {
            command.env(name, value);
        }
        command.cwd(self.root.join("work"));
        command
    }

    pub(crate) fn version(&self) -> Result<String> {
        let mut command = Command::new(&self.program);
        let said = command.arg("--version").env_clear().envs(self.variables()).output()?;
        // pi writes it to the other stream.
        let said = String::from_utf8([said.stdout, said.stderr].concat())?;
        Ok(said.lines().next().unwrap_or_default().trim().to_owned())
    }

    /// The bytes its installation takes: its npm package with what that brought along, or else its one program.
    pub(crate) fn installed_bytes(&self) -> Result<u64> {
        let program = self.program.canonicalize()?;
        bytes(
            npm_package(&program).as_deref().unwrap_or(&program),
            &mut BTreeSet::new(),
        )
    }

    /// What it started and what those started, a background server included. Its home folder gives them away.
    pub(crate) fn processes(&self, open: Option<u32>) -> Result<BTreeSet<u32>> {
        let list = |options: &[&str]| -> Result<String> {
            let said = Command::new("ps").args(options).output()?;
            Ok(String::from_utf8_lossy(&said.stdout).into_owned())
        };
        let show = if cfg!(target_os = "macos") { "-axwwE" } else { "axeww" };
        let home = format!("HOME={} ", self.home().display());
        let number = |line: &str| line.split_whitespace().next()?.parse::<u32>().ok();
        let mut found: BTreeSet<u32> = list(&[show, "-o", "pid=,command="])?
            .lines()
            .filter(|line| format!("{line} ").contains(&home))
            .filter_map(number)
            .collect();
        found.extend(open);
        let parents = list(&["-axo", "pid=,ppid="])?;
        let parents: Vec<(u32, u32)> = parents
            .lines()
            .filter_map(|line| {
                let (pid, parent) = line.trim().split_once(char::is_whitespace)?;
                Some((pid.parse().ok()?, parent.trim().parse().ok()?))
            })
            .collect();
        loop {
            let before = found.len();
            let children = parents.iter().filter(|(_, parent)| found.contains(parent));
            let children: Vec<u32> = children.map(|(pid, _)| *pid).collect();
            found.extend(children);
            if found.len() == before {
                return Ok(found);
            }
        }
    }

    /// Whether it has a background server. Without an open window, the one of `ez` ends by itself.
    pub(crate) fn has_server(&self) -> bool {
        matches!(self.name, "ez" | "opencode")
    }

    /// The process of the background server of `ez`, as `ez server` tells it.
    pub(crate) fn ez_server(&self) -> Result<u32> {
        let mut ask = Command::new(&self.program);
        let said = ask.arg("server").env_clear().envs(self.variables()).output()?;
        let said = String::from_utf8(said.stdout)?;
        let pid = said.lines().next().and_then(|line| line.rsplit_once("pid "));
        let (_, pid) = pid.with_context(|| format!("ez has no background server: {said}"))?;
        Ok(pid.trim().parse()?)
    }

    /// Stops its background server the way its own help says. A server that is killed instead can slow down the next
    /// start, which looks for it first.
    pub(crate) fn stop_server(&self) -> Result<()> {
        let word = if self.name == "ez" { "server" } else { "service" };
        let mut stop = Command::new(&self.program);
        let said = stop.args([word, "stop"]).env_clear().envs(self.variables()).output()?;
        ensure!(said.status.success(), "{} did not stop its server", self.name);
        Ok(())
    }

    /// Ends whatever it left running, and what that starts in its last moment.
    pub(crate) fn stop(&self) -> Result<()> {
        loop {
            let left = self.processes(None)?;
            if left.is_empty() {
                return Ok(());
            }
            for pid in left {
                // One that has just ended by itself is fine too.
                Command::new("/bin/kill").args(["-9", &pid.to_string()]).output()?;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The folder of the outermost npm package this file is in.
fn npm_package(file: &Path) -> Option<PathBuf> {
    let mut folder = PathBuf::new();
    let mut parts = file.components();
    for part in parts.by_ref() {
        folder.push(part);
        if part.as_os_str() == "node_modules" {
            break;
        }
    }
    let name = parts.next()?;
    folder.push(name);
    if name.as_os_str().to_string_lossy().starts_with('@') {
        folder.push(parts.next()?);
    }
    Some(folder)
}

/// What two names of one file have in common. Windows does not tell.
#[cfg(unix)]
fn inode(about: &std::fs::Metadata) -> Option<u64> {
    Some(about.ino())
}

#[cfg(not(unix))]
fn inode(_: &std::fs::Metadata) -> Option<u64> {
    None
}

/// Counts a file with two names once. Claude Code's program is one.
fn bytes(path: &Path, counted: &mut BTreeSet<u64>) -> Result<u64> {
    let about = std::fs::symlink_metadata(path)?;
    if !about.is_dir() {
        let again = inode(&about).is_some_and(|inode| !counted.insert(inode));
        return Ok(if again { 0 } else { about.len() });
    }
    std::fs::read_dir(path)?
        .map(|entry| bytes(&entry?.path(), counted))
        .sum()
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    #[cfg(unix)]
    use super::bytes;
    use super::npm_package;

    #[test]
    fn a_package_is_counted_with_what_it_brought_along() {
        let package = |file: &str| npm_package(Path::new(file));
        assert_eq!(package("/usr/local/bin/ez"), None);
        assert_eq!(
            package("/lib/node_modules/tool/node_modules/other/bin/x"),
            Some(PathBuf::from("/lib/node_modules/tool"))
        );
        assert_eq!(
            package("/lib/node_modules/@maker/tool/dist/cli.js"),
            Some(PathBuf::from("/lib/node_modules/@maker/tool"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_file_with_two_names_is_counted_once() -> anyhow::Result<()> {
        let folder = std::env::temp_dir().join(format!("ez-bytes-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("bin"))?;
        std::fs::write(folder.join("program"), [0; 100])?;
        std::fs::hard_link(folder.join("program"), folder.join("bin/program"))?;
        std::fs::write(folder.join("notes"), [0; 10])?;
        let size = bytes(&folder, &mut BTreeSet::new());
        std::fs::remove_dir_all(folder)?;
        assert_eq!(size?, 110);
        Ok(())
    }
}
