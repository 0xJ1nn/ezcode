//! Measures real cold-start time, peak RSS memory, and TUI render latency for `ez` and peers. With `tasks`,
//! gives them the same coding tasks instead.

mod options;
mod proxy;
mod tasks;
mod tools;
mod usage;

use std::process::{Command, ExitCode};
use std::time::Instant;

/// Number of timed cold-start invocations per CLI binary.
const RUNS: usize = 5;

struct Sample {
    name: String,
    path: String,
    avg_ms: f64,
    min_ms: f64,
    peak_rss_mb: Option<f64>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|first| first == "tasks") {
        return match tasks::run(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("ez-bench: {error:#}");
                ExitCode::FAILURE
            }
        };
    }
    let ez_bin = args.first().cloned().unwrap_or_else(|| "ez".to_owned());

    println!("ez-bench (real measurements, {RUNS} runs each)");
    println!(
        "{:<12} {:>10} {:>10} {:>12}  path",
        "binary", "avg_ms", "min_ms", "peak_rss_mb"
    );
    for (name, bin) in [
        ("ez", ez_bin.as_str()),
        ("claude", "claude"),
        ("opencode", "opencode"),
        ("codex", "codex"),
    ] {
        let Some(path) = which(bin) else {
            println!("{name:<12} {:>10} {:>10} {:>12}  not installed", "-", "-", "-");
            continue;
        };
        match measure_cli(name, &path) {
            Ok(sample) => {
                let rss = sample
                    .peak_rss_mb
                    .map_or_else(|| "-".to_owned(), |mb| format!("{mb:.2}"));
                println!(
                    "{:<12} {:>10.2} {:>10.2} {:>12}  {}",
                    sample.name, sample.avg_ms, sample.min_ms, rss, sample.path
                );
            }
            Err(err) => println!("{name:<12} error: {err}"),
        }
    }

    if let Some(ez_path) = which(&ez_bin)
        && let Ok(out) = Command::new(&ez_path).arg("bench-smoke").output()
        && out.status.success()
    {
        println!("\nez bench-smoke (120x40 Session frame render):");
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            println!("  {line}");
        }
    }
    ExitCode::SUCCESS
}

pub(crate) fn which(bin: &str) -> Option<String> {
    if bin.contains('/') && std::path::Path::new(bin).is_file() {
        return Some(bin.to_owned());
    }
    let out = Command::new("which").arg(bin).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if text.is_empty() { None } else { Some(text) }
}

fn measure_cli(name: &str, path: &str) -> Result<Sample, String> {
    let mut times = Vec::with_capacity(RUNS);
    let mut max_rss = None;
    for _ in 0..RUNS {
        let start = Instant::now();
        let output = if cfg!(target_os = "macos") {
            Command::new("/usr/bin/time").args(["-l", path, "--version"]).output()
        } else {
            Command::new(path).arg("--version").output()
        }
        .map_err(|e| e.to_string())?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        if !output.status.success() {
            return Err(format!("exited with {:?}", output.status.code()));
        }
        times.push(elapsed_ms);
        if cfg!(target_os = "macos") {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if let Some(bytes) = parse_macos_max_rss(&stderr) {
                let mb = bytes as f64 / (1024.0 * 1024.0);
                max_rss = Some(max_rss.map_or(mb, |prev: f64| prev.max(mb)));
            }
        }
    }
    let avg_ms = times.iter().sum::<f64>() / times.len() as f64;
    let min_ms = times.iter().copied().fold(f64::INFINITY, f64::min);
    Ok(Sample {
        name: name.to_owned(),
        path: path.to_owned(),
        avg_ms,
        min_ms,
        peak_rss_mb: max_rss,
    })
}

fn parse_macos_max_rss(stderr: &str) -> Option<u64> {
    for line in stderr.lines() {
        if line.contains("maximum resident set size") {
            return line.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}
