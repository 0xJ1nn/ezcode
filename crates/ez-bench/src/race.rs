//! Races `ez` against other coding CLIs: from launch until a letter typed meanwhile is on the screen, then the
//! memory they use while they wait, and the space they take on disk.

use std::cell::Cell;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

use crate::contenders::Contender;
use crate::process::memory_mb;
use crate::speed::median;
use crate::terminal::Terminal;

const ROUNDS: usize = 25;
const MEMORY_ROUNDS: usize = 5;
/// How long a tool may settle before its memory is read, and between two starts.
const SETTLE: Duration = Duration::from_secs(8);
const PAUSE: Duration = Duration::from_millis(300);
const ENDING: Duration = Duration::from_secs(3);
/// The first of 64 Cyrillic letters, one for each start of a tool. No start screen has any of them.
const FIRST_LETTER: u32 = 0x410;

const METHOD: &str = "Each start is timed from the launch in a new 120x40 terminal until a letter, typed every 5 ms \
    since the launch, is on the screen. Each start has a letter of its own, so unsent text that a tool kept does not \
    count. The tools take turns in a new random order each round. Each has a home folder of its own with its setup \
    finished, an empty project folder, a provider that cannot be reached and automatic updates off, and was started \
    once before for 8 s. ezCODE and opencode have another window open, so that their background servers are running, \
    except where the server is stopped before each start. Memory is the footprint of all processes of a tool 8 s \
    after its first screen, its background server included: what they have for themselves, also when it is compressed \
    or swapped out, without the pages of program files. Disk is the program, or the npm package with its \
    dependencies; Node.js itself is not counted.";

struct Runner {
    contender: Contender,
    /// How often it was opened.
    opened: Cell<u32>,
    starts: Vec<Duration>,
    memory: Vec<f64>,
}

/// Races the `ez` at this path, or the one in PATH, and writes every measurement to `results`.
pub(crate) fn run(args: &[String]) -> Result<()> {
    let (ez, results) = match args {
        [] => ("ez", None),
        [ez] => (ez.as_str(), None),
        [ez, results] => (ez.as_str(), Some(results)),
        _ => bail!("usage: ez-bench race [path to ez] [file for the results]"),
    };
    // The folder macOS keeps for temporary files has a path too long for the socket of a server.
    let all = PathBuf::from(format!("/tmp/ez-race-{}", std::process::id()));
    let measured = race(ez, &all);
    let removed = std::fs::remove_dir_all(&all);
    let measured = measured?;
    removed?;
    print(&measured);
    if let Some(file) = results {
        std::fs::write(file, report(&measured)?).with_context(|| format!("cannot write {file}"))?;
    }
    Ok(())
}

fn race(ez: &str, all: &Path) -> Result<Vec<Runner>> {
    let field = [
        ("ez", ez, false),
        ("ez", ez, true),
        ("opencode", "opencode", false),
        ("opencode", "opencode", true),
        ("omp", "omp", false),
        ("claude", "claude", false),
        ("codex", "codex", false),
        ("pi", "pi", false),
    ];
    let mut runners = Vec::new();
    for (name, program, alone) in field {
        match Contender::new(name, program, alone, all)? {
            Some(contender) => runners.push(Runner {
                contender,
                opened: Cell::new(0),
                starts: Vec::new(),
                memory: Vec::new(),
            }),
            None => println!("{name} is not installed"),
        }
    }
    let measured = measure(&mut runners);
    for runner in &runners {
        runner.contender.stop()?;
    }
    measured?;
    Ok(runners)
}

fn measure(runners: &mut [Runner]) -> Result<()> {
    let (mut kept, mut alone): (Vec<_>, Vec<_>) = runners.iter_mut().partition(|runner| !runner.contender.alone);
    let servers = kept.iter().filter(|runner| runner.contender.has_server());
    let windows: Vec<(Terminal, Duration)> = servers.map(|runner| open(runner)).collect::<Result<_>>()?;
    take_turns(&mut kept)?;
    for runner in kept.iter().filter(|runner| runner.contender.name == "ez") {
        runner.contender.ez_server()?;
    }
    drop(windows);
    for _ in 0..MEMORY_ROUNDS {
        // The servers that end with their last window are gone by then.
        std::thread::sleep(ENDING);
        let windows: Vec<(Terminal, Duration)> = kept.iter().map(|runner| open(runner)).collect::<Result<_>>()?;
        std::thread::sleep(SETTLE);
        for (runner, (terminal, _)) in kept.iter_mut().zip(&windows) {
            let processes = runner.contender.processes(Some(terminal.pid()?))?;
            if runner.contender.name == "ez" {
                let server = runner.contender.ez_server()?;
                ensure!(processes.contains(&server), "the background server of ez was not found");
            }
            let used = processes.into_iter().map(memory_mb).sum::<Result<f64>>()?;
            runner.memory.push(used);
        }
    }
    // They would share a port with the servers that are still running.
    for runner in &kept {
        runner.contender.stop()?;
    }
    take_turns(&mut alone)
}

fn take_turns(runners: &mut [&mut Runner]) -> Result<()> {
    let order = RandomState::new();
    // The first start of a tool makes its files and may download what it needs, so it gets time and does not count.
    for round in 0..=ROUNDS {
        runners.sort_by_key(|runner| order.hash_one((round, runner.contender.name)));
        for runner in runners.iter_mut() {
            let (terminal, time) = open(runner)?;
            if round == 0 {
                std::thread::sleep(SETTLE);
            } else {
                runner.starts.push(time);
            }
            drop(terminal);
            if runner.contender.alone {
                runner.contender.stop_server()?;
            }
            std::thread::sleep(PAUSE);
        }
    }
    Ok(())
}

/// Opens a tool, and says how long it took. Each time it gets another letter, since some keep unsent text.
fn open(runner: &Runner) -> Result<(Terminal, Duration)> {
    let count = runner.opened.replace(runner.opened.get() + 1);
    let letter = char::from_u32(FIRST_LETTER + count % 64).context("a letter")?;
    let mut terminal = Terminal::open(runner.contender.command())?;
    let time = terminal
        .type_until_shown(letter)
        .with_context(|| format!("{} did not start", runner.contender.name))?;
    Ok((terminal, time))
}

fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

fn label(contender: &Contender) -> String {
    let server = if contender.alone { ", server stopped" } else { "" };
    format!("{}{server}", contender.name)
}

fn print(runners: &[Runner]) {
    println!("{:<26} {:>10} {:>10} {:>10}  version", "", "start", "memory", "disk");
    for runner in runners {
        let megabytes = |value: Option<f64>| value.map_or_else(|| "-".to_owned(), |value| format!("{value:.0} MB"));
        let disk = runner.contender.installed_bytes().ok().map(|bytes| bytes as f64 / 1e6);
        println!(
            "{:<26} {:>7.0} ms {:>10} {:>10}  {}",
            label(&runner.contender),
            median(runner.starts.clone()),
            megabytes(middle(runner.memory.clone())),
            megabytes(disk),
            runner.contender.version().unwrap_or_default(),
        );
    }
}

fn report(runners: &[Runner]) -> Result<String> {
    let tenth = |value: f64| (value * 10.0).round() / 10.0;
    let mut tools = Vec::new();
    for runner in runners {
        let starts = runner.starts.iter().map(|time| tenth(time.as_secs_f64() * 1000.0));
        let memory: Vec<f64> = runner.memory.iter().copied().map(tenth).collect();
        tools.push(json!({
            "name": label(&runner.contender),
            "version": runner.contender.version()?,
            "start_ms": tenth(median(runner.starts.clone())),
            "memory_mb": middle(memory.clone()),
            "disk_mb": tenth(runner.contender.installed_bytes()? as f64 / 1e6),
            "starts_ms": starts.collect::<Vec<_>>(),
            "memories_mb": memory,
        }));
    }
    let results = json!({
        "date": said("date", &["-u", "+%Y-%m-%d"])?,
        "commit": said("git", &["rev-parse", "HEAD"])?,
        "computer": computer()?,
        "method": METHOD,
        "tools": tools,
    });
    Ok(format!("{}\n", serde_json::to_string_pretty(&results)?))
}

fn computer() -> Result<Value> {
    if !cfg!(target_os = "macos") {
        return Ok(json!({"system": said("uname", &["-srm"])?}));
    }
    let memory: u64 = said("sysctl", &["-n", "hw.memsize"])?.parse()?;
    Ok(json!({
        "model": said("sysctl", &["-n", "hw.model"])?,
        "chip": said("sysctl", &["-n", "machdep.cpu.brand_string"])?,
        "memory_gb": memory >> 30,
        "system": format!("macOS {}", said("sw_vers", &["-productVersion"])?),
    }))
}

fn said(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program).args(args).output()?;
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
