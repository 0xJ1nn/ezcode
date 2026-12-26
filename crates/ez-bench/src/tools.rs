//! How each tool is started: as after a fresh install, with the benchmark's model, and fenced in.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::json;
use tokio::process::Command;

/// The tools in the order of the report.
pub(crate) const TOOLS: [&str; 4] = ["ez", "claude", "codex", "opencode"];

/// The folder of one run. The tool can write here and nowhere else.
pub(crate) struct Room {
    pub(crate) root: PathBuf,
}

impl Room {
    pub(crate) fn new(root: PathBuf) -> Result<Self> {
        for folder in ["work", "home", "tmp"] {
            std::fs::create_dir_all(root.join(folder))?;
        }
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    pub(crate) fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// A command that cannot write outside the room, read the user's files or reach the network. With `port` it can
    /// reach that port and servers it starts itself, but none that ran on this computer before.
    pub(crate) fn command(&self, program: &Path, port: Option<u16>) -> Result<Command> {
        if !cfg!(target_os = "macos") {
            bail!("the tasks need the sandbox of macOS");
        }
        let program = program
            .canonicalize()
            .with_context(|| format!("cannot find {}", program.display()))?;
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).canonicalize()?;
        // Without the programs in the home folder, which are the user's own and cannot be read here.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::split_paths(&path).filter(|folder| !folder.starts_with(&home));
        let mut command = Command::new("/usr/bin/sandbox-exec");
        command
            .args([
                "-p",
                &fence(&self.root, &home, program.parent().unwrap_or(&program), port)?,
            ])
            .arg(&program)
            .current_dir(self.work())
            .env_clear()
            .env("PATH", std::env::join_paths(path)?)
            .env("HOME", self.root.join("home"))
            .env("TMPDIR", self.root.join("tmp"))
            // Where zsh keeps here-documents.
            .env("TMPPREFIX", self.root.join("tmp/zsh"))
            .env("LANG", "en_US.UTF-8")
            .stdin(Stdio::null());
        #[cfg(unix)]
        command.process_group(0);
        Ok(command)
    }

    /// Runs a command to its end, or until `limit`. `None` when it was stopped.
    pub(crate) async fn run(
        &self,
        mut command: Command,
        log: &str,
        limit: Duration,
    ) -> Result<Option<(bool, Duration)>> {
        let log = File::create(self.root.join(log))?;
        let start = Instant::now();
        let mut child = command.stdout(log.try_clone()?).stderr(log).spawn()?;
        let group = child.id().map(|id| format!("-{id}"));
        let ended = tokio::time::timeout(limit, child.wait()).await;
        let time = start.elapsed();
        // Whatever it started and left behind goes too.
        if let Some(group) = group {
            let kill = Command::new("/bin/kill")
                .args(["-9", "--", &group])
                .stderr(Stdio::null())
                .status();
            kill.await?;
        }
        Ok(match ended {
            Ok(status) => Some((status?.success(), time)),
            Err(_) => None,
        })
    }
}

fn fence(room: &Path, home: &Path, program: &Path, port: Option<u16>) -> Result<String> {
    let quoted = |path: &Path| format!("(subpath {:?})", path.display().to_string());
    // The tests and solutions of the tasks, and what other tools did.
    let hidden = [Some(Path::new(env!("CARGO_MANIFEST_DIR"))), room.parent()];
    let hidden: String = hidden.into_iter().flatten().map(quoted).collect();
    let (room, home, program) = (quoted(room), quoted(home), quoted(program));
    let mut local = String::new();
    if let Some(port) = port {
        local.push_str("(allow network-bind network-inbound (local ip \"localhost:*\"))");
        local.push_str("(allow network-outbound (remote ip \"localhost:*\"))");
        for taken in taken_ports()?.into_iter().filter(|taken| *taken != port) {
            local.push_str(&format!("(deny network-outbound (remote ip \"localhost:{taken}\"))"));
        }
    }
    Ok(format!(
        "(version 1)(allow default)
         (deny file-write*)(allow file-write* {room} (subpath \"/dev\"))
         (deny file-read-data {home})(allow file-read-data {program})
         (deny file-read-data {hidden})(allow file-read-data {room})
         (deny network*)(allow network* (local unix-socket {room}) (remote unix-socket {room})){local}
         (deny mach-lookup (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.securityd.xpc\"))"
    ))
}

/// The ports on which something already listens on this computer.
fn taken_ports() -> Result<BTreeSet<u16>> {
    let list = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-Fn"])
        .output()?;
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    let port = |line: &str| line.rsplit(':').next()?.parse().ok();
    Ok(list.lines().filter_map(port).collect())
}

/// The command that gives `tool` a task. Each one may do everything without asking: the room is the limit.
pub(crate) fn start(tool: &str, program: &Path, room: &Room, port: u16, model: &str, task: &str) -> Result<Command> {
    let address = format!("http://127.0.0.1:{port}");
    let home = room.root.join("home");
    let write = |file: &str, text: String| -> Result<()> {
        let file = home.join(file);
        std::fs::create_dir_all(file.parent().unwrap_or(&home))?;
        Ok(std::fs::write(file, text)?)
    };
    let mut command = room.command(program, Some(port))?;
    match tool {
        "ez" => {
            let config = json!({
                "provider": "bench", "model": model, "base_url": format!("{address}/v1"), "onboarded": true,
                "permissions": { "sandbox": false },
            });
            write(".config/ezcode/config.jsonc", config.to_string())?;
            command.args(["--yes", "--json", task]);
        }
        "claude" => {
            command
                .args([
                    "-p",
                    task,
                    "--model",
                    model,
                    "--output-format",
                    "stream-json",
                    "--verbose",
                ])
                .args([
                    "--permission-mode",
                    "acceptEdits",
                    "--allowedTools",
                    "Bash",
                    "Edit",
                    "Write",
                    "Read",
                ])
                // Without it, its shell needs a folder outside the room.
                .env("CLAUDE_CODE_TMPDIR", room.root.join("tmp"))
                .env("ANTHROPIC_BASE_URL", address)
                .env("ANTHROPIC_AUTH_TOKEN", "none")
                .env("ANTHROPIC_DEFAULT_HAIKU_MODEL", model)
                .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
        }
        "codex" => {
            let config = format!(
                "model = {model:?}\nmodel_provider = \"bench\"\napproval_policy = \"never\"\n\
                 sandbox_mode = \"danger-full-access\"\n\n[model_providers.bench]\nname = \"bench\"\n\
                 base_url = \"{address}/v1\"\nwire_api = \"responses\"\n"
            );
            write(".codex/config.toml", config)?;
            command.args(["exec", "--json", task]);
        }
        "opencode" => {
            let config = json!({
                "$schema": "https://opencode.ai/config.json",
                "model": format!("bench/{model}"),
                "small_model": format!("bench/{model}"),
                "providers": { "bench": {
                    "name": "bench",
                    "package": "@opencode/ai/providers/openai-compatible",
                    "settings": { "baseURL": format!("{address}/v1"), "apiKey": "none" },
                    "models": { model: { "name": model } },
                } },
            });
            write(".config/opencode/opencode.json", config.to_string())?;
            // On first use it downloads ripgrep, which the room does not allow, so it gets the copy it has here.
            let search = ".cache/opencode/bin/rg";
            let here = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(search);
            if here.is_file() {
                std::fs::create_dir_all(home.join(".cache/opencode/bin"))?;
                std::fs::copy(here, home.join(search))?;
            }
            command.args([
                "run",
                "--standalone",
                "--auto",
                "--format",
                "json",
                "--model",
                &format!("bench/{model}"),
                task,
            ]);
        }
        _ => bail!("there is no tool called {tool}"),
    }
    Ok(command)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use anyhow::Result;

    use super::Room;

    async fn works(room: &Room, script: &str, port: Option<u16>) -> Result<bool> {
        let mut command = room.command(Path::new("/bin/sh"), port)?;
        command.args(["-c", script]);
        let ended = room.run(command, "log", Duration::from_secs(20)).await?;
        Ok(ended.is_some_and(|(worked, _)| worked))
    }

    async fn check() -> Result<()> {
        let root = std::env::temp_dir().join(format!("ez-room-{}", std::process::id()));
        let room = Room::new(root.join("one"))?;
        std::fs::create_dir(root.join("other"))?;
        std::fs::write(root.join("other/solution"), "secret")?;
        let outside = root.with_extension("outside");
        std::fs::write(&outside, "before")?;
        let open = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let other = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let (open, other) = (open.local_addr()?.port(), other.local_addr()?.port());
        let reach = |port| format!("nc -z -G 2 127.0.0.1 {port}");

        assert!(
            works(
                &room,
                "echo a > file && cat file && rm file && echo b > $TMPDIR/c",
                None
            )
            .await?
        );
        assert!(works(&room, "zsh -c 'cat <<< text'", None).await?);
        assert!(!works(&room, &format!("echo a > {}", outside.display()), None).await?);
        assert_eq!(std::fs::read_to_string(&outside)?, "before");
        let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/tasks/round-durations/tests/test.sh");
        assert!(Path::new(tests).is_file());
        assert!(!works(&room, &format!("cat {tests}"), None).await?);
        assert!(!works(&room, "cat ../../other/solution", None).await?);
        assert!(!works(&room, &format!("ls {}", home()), None).await?);
        assert!(works(&room, &reach(open), Some(open)).await?);
        assert!(!works(&room, &reach(other), Some(open)).await?);
        assert!(!works(&room, "nc -z -G 2 1.1.1.1 443", Some(open)).await?);
        let own = "nc -l 127.0.0.1 47391 & sleep 0.3; nc -z -G 2 127.0.0.1 47391";
        assert!(works(&room, own, Some(open)).await?);
        assert!(
            works(&room, "test -z \"$CARGO_MANIFEST_DIR\"", None).await?,
            "nothing of this environment is passed on"
        );
        std::fs::remove_file(outside)?;
        Ok(std::fs::remove_dir_all(root)?)
    }

    fn home() -> String {
        std::env::var("HOME").unwrap_or_default()
    }

    #[test]
    fn a_tool_cannot_leave_its_room() -> Result<()> {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
        runtime.block_on(check())
    }
}
