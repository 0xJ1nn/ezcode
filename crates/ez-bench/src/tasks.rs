//! Gives every tool the same coding tasks and reports what came of it.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::json;
use tokio::process::Command;

use crate::options::{HELP, Options};
use crate::proxy::{Proxy, Upstream};
use crate::tools::{Room, TOOLS, start};
use crate::usage::Usage;
use crate::which;

/// How long the tests of a task may take.
const TEST_LIMIT: Duration = Duration::from_secs(120);

/// A folder with `instruction.md`, `environment`, `solution/solve.sh` and `tests/test.sh`.
struct Task {
    name: String,
    folder: PathBuf,
}

/// What came of one run.
struct Outcome {
    passed: bool,
    usage: Usage,
    seconds: f64,
}

/// Runs `ez-bench tasks`.
pub(crate) fn run(args: &[String]) -> Result<()> {
    if args.iter().any(|arg| arg == "--help") {
        println!("{HELP}");
        return Ok(());
    }
    let options = Options::parse(args)?;
    let tasks = tasks(&options.tasks)?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    if options.check {
        runtime.block_on(check(&tasks))
    } else {
        runtime.block_on(compare(&options, &tasks))
    }
}

fn tasks(wanted: &[String]) -> Result<Vec<Task>> {
    let mut tasks = Vec::new();
    for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tasks"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if Options::wants(wanted, &name) {
            tasks.push(Task {
                name,
                folder: entry.path(),
            });
        }
    }
    tasks.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(tasks)
}

/// A task counts only when its tests fail before the solution and pass after it.
async fn check(tasks: &[Task]) -> Result<()> {
    let root = std::env::temp_dir().join(format!("ez-bench-{}", std::process::id()));
    let mut wrong = 0;
    for task in tasks {
        let room = Room::new(root.join(&task.name))?;
        task.prepare(&room).await?;
        let before = task.passes(&room).await?;
        shell(&room, &task.folder.join("solution/solve.sh"), "solution.log").await?;
        let after = task.passes(&room).await?;
        let fine = !before && after;
        wrong += usize::from(!fine);
        println!(
            "{:<20} before the solution: {}, after it: {}{}",
            task.name,
            word(before),
            word(after),
            if fine { "" } else { "  <- wrong" }
        );
    }
    std::fs::remove_dir_all(root)?;
    if wrong > 0 {
        bail!("{wrong} tasks do not work");
    }
    Ok(())
}

fn word(passed: bool) -> &'static str {
    if passed { "passed" } else { "failed" }
}

/// Runs a script of the task in the room.
async fn shell(room: &Room, script: &Path, log: &str) -> Result<bool> {
    // The room cannot read the folder of the tasks, so the tool cannot either. The script gets a copy.
    let copy = room.root.join("script");
    let folder = script.parent().context("a script without a folder")?;
    copy_folder(folder, &copy)?;
    let mut command = room.command(Path::new("/bin/sh"), None)?;
    command.arg(copy.join(script.file_name().unwrap_or_default()));
    let ended = room.run(command, log, TEST_LIMIT).await?;
    std::fs::remove_dir_all(copy)?;
    Ok(ended.is_some_and(|(passed, _)| passed))
}

impl Task {
    async fn prepare(&self, room: &Room) -> Result<()> {
        copy_folder(&self.folder.join("environment"), &room.work())?;
        git(room, &["init", "-q"]).await?;
        git(room, &["add", "."]).await?;
        git(room, &["commit", "-q", "-m", "Start"]).await.map(drop)
    }

    async fn passes(&self, room: &Room) -> Result<bool> {
        shell(room, &self.folder.join("tests/test.sh"), "tests.log").await
    }
}

async fn git(room: &Room, args: &[&str]) -> Result<Vec<u8>> {
    let mut command = Command::new("git");
    command.current_dir(room.work()).env("HOME", room.root.join("home"));
    command
        .args(["-c", "user.name=bench", "-c", "user.email=bench@localhost"])
        .args(args);
    let done = command.output().await?;
    if !done.status.success() {
        bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr));
    }
    Ok(done.stdout)
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

async fn compare(options: &Options, tasks: &[Task]) -> Result<()> {
    let key = std::env::var(&options.key_env).with_context(|| format!("{} is not set", options.key_env))?;
    std::fs::create_dir_all(&options.out)?;
    let mut results = OpenOptions::new()
        .create(true)
        .append(true)
        .open(options.out.join("results.jsonl"))?;
    let upstream = Upstream {
        address: options.upstream.clone(),
        key,
        model: options.model.clone(),
    };
    println!(
        "{:<10} {:<20} {:>7} {:>7} {:>9} {:>9} {:>9} {:>8} {:>9}",
        "tool", "task", "result", "time", "requests", "input", "cached", "output", "cost"
    );
    let mut tools = Vec::new();
    for tool in TOOLS.into_iter().filter(|tool| Options::wants(&options.tools, tool)) {
        match which(if tool == "ez" { &options.ez } else { tool }) {
            Some(program) => tools.push((tool, program, Vec::new())),
            None => println!("{tool:<10} not installed"),
        }
    }
    // The tools take turns, so a slow hour of the provider is slow for all of them.
    for run in 1..=options.repeat {
        for task in tasks {
            for (tool, program, outcomes) in &mut tools {
                let room = Room::new(options.out.join(format!("{tool}-{}-{run}", task.name)))?;
                let outcome = attempt(
                    options,
                    &upstream,
                    (tool, Path::new(program)),
                    task,
                    &room,
                    &mut results,
                )
                .await?;
                print_line(options, tool, &task.name, &outcome, word(outcome.passed));
                outcomes.push(outcome);
            }
        }
    }
    println!();
    for (tool, _, outcomes) in tools {
        let mut all = Outcome {
            passed: true,
            usage: Usage::default(),
            seconds: 0.0,
        };
        for outcome in &outcomes {
            all.usage += outcome.usage;
            all.seconds += outcome.seconds;
        }
        let passed = outcomes.iter().filter(|outcome| outcome.passed).count();
        print_line(options, tool, "all", &all, &format!("{passed}/{}", outcomes.len()));
    }
    Ok(())
}

async fn attempt(
    options: &Options,
    upstream: &Upstream,
    (tool, program): (&str, &Path),
    task: &Task,
    room: &Room,
    results: &mut File,
) -> Result<Outcome> {
    task.prepare(room).await?;
    let instruction = std::fs::read_to_string(task.folder.join("instruction.md"))?;
    let proxy = Proxy::start(upstream.clone()).await?;
    let command = start(tool, program, room, proxy.port, &upstream.model, instruction.trim())?;
    let ended = room.run(command, "tool.log", options.limit).await?;
    let counts = proxy.stop();
    git(room, &["add", "--all"]).await?;
    std::fs::write(room.root.join("changes.diff"), git(room, &["diff", "--cached"]).await?)?;
    let outcome = Outcome {
        passed: task.passes(room).await?,
        usage: counts.usage,
        seconds: ended.map_or(options.limit, |(_, time)| time).as_secs_f64(),
    };
    let line = json!({
        "tool": tool, "task": task.name, "model": upstream.model, "passed": outcome.passed,
        "ended": match ended { Some((true, _)) => "done", Some((false, _)) => "error", None => "stopped" },
        "seconds": outcome.seconds, "requests": outcome.usage.requests, "input": outcome.usage.input,
        "cached": outcome.usage.cached, "output": outcome.usage.output,
        "cost": options.price.map(|price| price.of(outcome.usage)), "problems": counts.problems,
    });
    writeln!(results, "{line}")?;
    Ok(outcome)
}

fn print_line(options: &Options, tool: &str, task: &str, outcome: &Outcome, result: &str) {
    let Usage {
        requests,
        input,
        cached,
        output,
    } = outcome.usage;
    let cost = options
        .price
        .map_or_else(|| "-".to_owned(), |price| format!("${:.4}", price.of(outcome.usage)));
    println!(
        "{tool:<10} {task:<20} {result:>7} {:>6.0}s {requests:>9} {input:>9} {cached:>9} {output:>8} {cost:>9}",
        outcome.seconds
    );
}
