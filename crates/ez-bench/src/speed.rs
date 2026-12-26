//! Measures `ez` in a terminal, with a long session open, and compares it with the speed targets.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use ez_models::{ModelEntry, Thinks};
use ez_protocol::{Event, ModelId, TokenUsage, ToolResult};
use portable_pty::CommandBuilder;
use serde_json::json;

use crate::terminal::Terminal;

const FIRST_FRAME_MS: f64 = 50.0;
const KEY_MS: f64 = 16.0;
const IDLE_CPU_PERCENT: f64 = 1.0;
const MEMORY_MB: f64 = 80.0;

const STARTS: usize = 11;
const KEYS: usize = 101;
const IDLE: Duration = Duration::from_secs(10);
/// The long session: each turn reads a file of 200 lines and gets a reply of three paragraphs.
const TURNS: usize = 300;
/// About as many as the public list of models has.
const MODELS: usize = 10_000;
const SESSION: &str = "long";
const LAST_WORDS: &str = "Finished.";

/// Measures the `ez` at this path, or the one beside this program, and fails when it misses a target.
pub(crate) fn run(ez: Option<&String>) -> Result<()> {
    let ez = match ez {
        Some(path) => PathBuf::from(path),
        None => std::env::current_exe()?.with_file_name("ez"),
    };
    let ez = ez
        .canonicalize()
        .with_context(|| format!("no ez at {}", ez.display()))?;
    let home = Home::new(ez)?;
    let measured = measure(&home);
    let stopped = home.ez(&["server", "stop"]);
    std::fs::remove_dir_all(&home.root)?;
    let results = measured?;
    stopped?;
    judge(&results)
}

/// Prints the measurements, and fails when one misses its target.
fn judge(results: &[Measured]) -> Result<()> {
    println!("{:<34} {:>10} {:>10}", "", "measured", "target");
    for one in results {
        let miss = if one.value < one.target { "" } else { "  missed" };
        println!(
            "{:<34} {:>7.1} {:<2} {:>7.0} {}{miss}",
            one.name, one.value, one.unit, one.target, one.unit
        );
    }
    ensure!(
        results.iter().all(|one| one.value < one.target),
        "a speed target is missed"
    );
    Ok(())
}

struct Measured {
    name: &'static str,
    value: f64,
    target: f64,
    unit: &'static str,
}

fn measure(home: &Home) -> Result<[Measured; 4]> {
    // The first start also starts the background server, which later ones find.
    let starts = (0..STARTS).map(|_| Terminal::open(home.command(&[]))?.first_frame());
    let first_frame = median(starts.collect::<Result<_>>()?);

    let mut terminal = Terminal::open(home.command(&["--resume", SESSION]))?;
    terminal.frame_with(LAST_WORDS)?;
    std::thread::sleep(Duration::from_secs(1));
    let mut keys = Vec::new();
    for _ in 0..KEYS {
        // No sequence that moves the cursor or sets a colour has this letter.
        keys.push(terminal.press("W")?);
        std::thread::sleep(Duration::from_millis(30));
    }

    std::thread::sleep(Duration::from_secs(1));
    let processes = [terminal.pid()?, home.server_pid()?];
    let before = total(&processes, cpu_seconds)?;
    std::thread::sleep(IDLE);
    let busy = total(&processes, cpu_seconds)? - before;
    Ok([
        Measured {
            name: "start to first frame",
            value: first_frame,
            target: FIRST_FRAME_MS,
            unit: "ms",
        },
        Measured {
            name: "key to screen, long session",
            value: median(keys),
            target: KEY_MS,
            unit: "ms",
        },
        Measured {
            name: "CPU while waiting, with server",
            value: busy / IDLE.as_secs_f64() * 100.0,
            target: IDLE_CPU_PERCENT,
            unit: "%",
        },
        Measured {
            name: "memory, long session, with server",
            value: total(&processes, memory_mb)?,
            target: MEMORY_MB,
            unit: "MB",
        },
    ])
}

/// In milliseconds. One slow run says more about the computer than about `ez`.
pub(crate) fn median(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1000.0
}

fn total(processes: &[u32], of: fn(u32) -> Result<f64>) -> Result<f64> {
    processes.iter().map(|pid| of(*pid)).sum()
}

/// What Activity Monitor shows. `ps` leaves out memory that macOS has compressed, so its number falls when the
/// computer is short of memory.
#[cfg(target_os = "macos")]
pub(crate) fn memory_mb(pid: u32) -> Result<f64> {
    let said = Command::new("/usr/bin/footprint")
        .args(["--format", "bytes", "-p", &pid.to_string()])
        .output()?;
    let said = String::from_utf8(said.stdout)?;
    let (_, rest) = said
        .split_once("phys_footprint: ")
        .with_context(|| format!("footprint gave no number for process {pid}"))?;
    let bytes = rest.split_whitespace().next().unwrap_or_default();
    Ok(bytes.parse::<f64>()? / 1_000_000.0)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn memory_mb(pid: u32) -> Result<f64> {
    Ok(ps("rss=", pid)?.parse::<f64>()? * 1024.0 / 1_000_000.0)
}

#[cfg(target_os = "macos")]
fn cpu_seconds(pid: u32) -> Result<f64> {
    let time = ps("time=", pid)?;
    let (minutes, seconds) = time.rsplit_once(':').context("ps gave no time")?;
    let minutes: f64 = minutes.rsplit(':').next().unwrap_or(minutes).parse()?;
    Ok(minutes * 60.0 + seconds.parse::<f64>()?)
}

/// `ps` counts whole seconds here. The kernel counts hundredths.
#[cfg(not(target_os = "macos"))]
fn cpu_seconds(pid: u32) -> Result<f64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let (_, fields) = stat.rsplit_once(')').context("unknown process state")?;
    let ticks = fields.split_whitespace().skip(11).take(2);
    Ok(ticks.map(str::parse::<f64>).sum::<Result<f64, _>>()? / 100.0)
}

fn ps(field: &str, pid: u32) -> Result<String> {
    let said = Command::new("ps")
        .args(["-o", field, "-p", &pid.to_string()])
        .output()?;
    ensure!(said.status.success(), "process {pid} has ended");
    Ok(String::from_utf8(said.stdout)?.trim().to_owned())
}

/// A home folder with a list of models and one long session.
struct Home {
    root: PathBuf,
    ez: PathBuf,
}

impl Home {
    fn new(ez: PathBuf) -> Result<Self> {
        let root = std::env::temp_dir().join(format!("ez-speed-{}", std::process::id()));
        for dir in ["work", "config/ezcode", "cache/ezcode", "state/ezcode/sessions"] {
            std::fs::create_dir_all(root.join(dir))?;
        }
        let root = root.canonicalize()?;
        let config =
            json!({"onboarded": true, "provider": "lab", "model": "lab-1", "base_url": "http://127.0.0.1:9/v1"});
        std::fs::write(root.join("config/ezcode/config.jsonc"), config.to_string())?;
        let catalog = json!({"models": models(), "providers": []});
        std::fs::write(root.join("cache/ezcode/catalog-7.json"), catalog.to_string())?;
        std::fs::write(
            root.join(format!("state/ezcode/sessions/{SESSION}.jsonl")),
            long_session(&root.join("work"))?,
        )?;
        Ok(Self { root, ez })
    }

    fn variables(&self) -> [(&'static str, String); 7] {
        let at = |dir: &str| self.root.join(dir).display().to_string();
        [
            ("HOME", at("")),
            ("XDG_CONFIG_HOME", at("config")),
            ("XDG_CACHE_HOME", at("cache")),
            ("XDG_STATE_HOME", at("state")),
            ("PATH", "/usr/bin:/bin".to_owned()),
            ("TERM", "xterm-256color".to_owned()),
            ("HTTPS_PROXY", "http://127.0.0.1:9".to_owned()),
        ]
    }

    fn command(&self, args: &[&str]) -> CommandBuilder {
        let mut command = CommandBuilder::new(&self.ez);
        command.env_clear();
        for (name, value) in self.variables() {
            command.env(name, value);
        }
        command.args(args);
        command.cwd(self.root.join("work"));
        command
    }

    fn ez(&self, args: &[&str]) -> Result<String> {
        let said = Command::new(&self.ez)
            .args(args)
            .env_clear()
            .envs(self.variables())
            .current_dir(self.root.join("work"))
            .output()?;
        Ok(String::from_utf8(said.stdout)?)
    }

    fn server_pid(&self) -> Result<u32> {
        let said = self.ez(&["server"])?;
        let Some((_, pid)) = said.lines().next().and_then(|line| line.rsplit_once("pid ")) else {
            bail!("ez has no background server: {said}");
        };
        Ok(pid.trim().parse()?)
    }
}

fn models() -> Vec<ModelEntry> {
    let entry = |number| ModelEntry {
        provider: format!("provider-{}", number % 100),
        id: format!("maker/model-{number}"),
        label: format!("Model {number}"),
        address: None,
        format: None,
        context_window: 200_000,
        input_per_million: Some(1.0),
        output_per_million: Some(5.0),
        cache_read_per_million: Some(0.1),
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: Some(true),
        max_output: Some(64_000),
        thinks: Thinks::default(),
        released: None,
    };
    (0..MODELS).map(entry).collect()
}

fn long_session(work: &Path) -> Result<String> {
    let session_id = SESSION.to_owned();
    let mut events = vec![Event::SessionStarted {
        session_id: session_id.clone(),
        cwd: work.display().to_string(),
        model: ModelId {
            provider: "lab".to_owned(),
            id: "lab-1".to_owned(),
        },
        at: "2026-01-01T00:00:00Z".to_owned(),
    }];
    let mut file = String::new();
    for line in 1..=200 {
        writeln!(file, "{line}\tlet total_{line} = prices.iter().sum::<u64>();")?;
    }
    let paragraph =
        "The total is counted **once** per order, in `total.rs`, so a second call reads it again. ".repeat(4);
    for turn in 1..=TURNS {
        let (message_id, call_id) = (format!("reply-{turn}"), format!("call-{turn}"));
        let last = if turn == TURNS { LAST_WORDS } else { "Next." };
        events.extend([
            Event::MessageUser {
                session_id: session_id.clone(),
                message_id: format!("user-{turn}"),
                text: format!("Check part {turn} of the order code"),
                images: Vec::new(),
            },
            Event::ToolCall {
                session_id: session_id.clone(),
                call_id: call_id.clone(),
                name: "read".to_owned(),
                input: json!({"path": format!("src/part_{turn}.rs")}),
            },
            Event::ToolResultEvent {
                session_id: session_id.clone(),
                call_id,
                result: ToolResult::Ok {
                    output: json!(file.clone()),
                },
            },
            Event::MessageDelta {
                session_id: session_id.clone(),
                message_id: message_id.clone(),
                text: format!("{paragraph}\n\n{paragraph}\n\n{paragraph}\n\n{last}"),
            },
            Event::MessageDone {
                session_id: session_id.clone(),
                message_id,
                usage: TokenUsage {
                    input_tokens: 40_000,
                    output_tokens: 300,
                    cache_read_tokens: 0,
                    cache_write_tokens: 0,
                },
                truncated: false,
            },
        ]);
    }
    let mut log = String::new();
    for event in &events {
        writeln!(log, "{}", serde_json::to_string(event)?)?;
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Measured, cpu_seconds, judge, median, memory_mb};

    fn measured(value: f64) -> Measured {
        Measured {
            name: "key to screen",
            value,
            target: 16.0,
            unit: "ms",
        }
    }

    #[test]
    fn a_missed_target_is_a_failure() {
        assert!(judge(&[measured(2.0), measured(15.9)]).is_ok());
        assert!(judge(&[measured(2.0), measured(16.0)]).is_err());
    }

    #[test]
    fn one_slow_run_does_not_decide() {
        let times = [3, 900, 2, 4, 5].map(Duration::from_millis);
        assert!((median(times.to_vec()) - 4.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_busy_process_is_seen_as_busy() -> anyhow::Result<()> {
        let before = cpu_seconds(std::process::id())?;
        let started = Instant::now();
        while cpu_seconds(std::process::id())? - before < 0.05 {
            anyhow::ensure!(started.elapsed() < Duration::from_secs(20), "no CPU time was counted");
        }
        assert!(memory_mb(std::process::id())? > 1.0);
        Ok(())
    }
}
