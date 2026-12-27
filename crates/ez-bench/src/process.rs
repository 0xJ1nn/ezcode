//! What a running process takes: its memory, and the CPU time it has used.

#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "macos")]
use anyhow::ensure;
use anyhow::{Context, Result};

/// The memory that a process has for itself, as Activity Monitor shows it. `ps` leaves out memory that macOS has
/// compressed, so its number falls when the computer is short of memory.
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

/// The memory that a process has for itself, swapped out or not. `ps` also counts the pages of the program file that
/// are in memory, and how many those are depends on the page cache.
#[cfg(not(target_os = "macos"))]
pub(crate) fn memory_mb(pid: u32) -> Result<f64> {
    own_memory_mb(&std::fs::read_to_string(format!("/proc/{pid}/status"))?)
        .with_context(|| format!("cannot tell the memory of process {pid}"))
}

#[cfg(not(target_os = "macos"))]
fn own_memory_mb(status: &str) -> Result<f64> {
    let field = |name: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
    };
    // It has ended and has no memory, but the program that started it has not asked how it ended.
    if field("State").is_some_and(|state| state.trim().starts_with('Z')) {
        return Ok(0.0);
    }
    let mut kibibytes = 0.0;
    for name in ["RssAnon", "RssShmem", "VmSwap"] {
        let size = field(name).with_context(|| format!("the kernel gave no {name}"))?;
        kibibytes += size.trim().trim_end_matches(" kB").parse::<f64>()?;
    }
    Ok(kibibytes * 1024.0 / 1_000_000.0)
}

#[cfg(target_os = "macos")]
pub(crate) fn cpu_seconds(pid: u32) -> Result<f64> {
    let time = ps("time=", pid)?;
    let (minutes, seconds) = time.rsplit_once(':').context("ps gave no time")?;
    let minutes: f64 = minutes.rsplit(':').next().unwrap_or(minutes).parse()?;
    Ok(minutes * 60.0 + seconds.parse::<f64>()?)
}

/// `ps` counts whole seconds here. The kernel counts hundredths.
#[cfg(not(target_os = "macos"))]
pub(crate) fn cpu_seconds(pid: u32) -> Result<f64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let (_, fields) = stat.rsplit_once(')').context("unknown process state")?;
    let ticks = fields.split_whitespace().skip(11).take(2);
    Ok(ticks.map(str::parse::<f64>).sum::<Result<f64, _>>()? / 100.0)
}

#[cfg(target_os = "macos")]
fn ps(field: &str, pid: u32) -> Result<String> {
    let said = Command::new("ps")
        .args(["-o", field, "-p", &pid.to_string()])
        .output()?;
    ensure!(said.status.success(), "process {pid} has ended");
    Ok(String::from_utf8(said.stdout)?.trim().to_owned())
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::time::{Duration, Instant};

    #[cfg(not(target_os = "macos"))]
    use super::own_memory_mb;
    #[cfg(unix)]
    use super::{cpu_seconds, memory_mb};

    #[cfg(unix)]
    #[test]
    fn a_busy_process_is_seen_as_busy() -> anyhow::Result<()> {
        let before = cpu_seconds(std::process::id())?;
        let started = Instant::now();
        while cpu_seconds(std::process::id())? - before < 0.05 {
            anyhow::ensure!(started.elapsed() < Duration::from_secs(20), "no CPU time was counted");
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn memory_in_use_is_counted() -> anyhow::Result<()> {
        let before = memory_mb(std::process::id())?;
        let used = std::hint::black_box(vec![1_u8; 64_000_000]);
        let grown = memory_mb(std::process::id())? - before;
        assert!((60.0..80.0).contains(&grown), "64 MB in use were counted as {grown} MB");
        drop(used);
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_pages_of_the_program_file_are_not_counted() -> anyhow::Result<()> {
        let status = |file: u32| {
            format!(
                "Name:\tez\nState:\tS (sleeping)\nVmRSS:\t{} kB\nRssAnon:\t   30000 kB\nRssFile:\t{file} kB\n\
                 RssShmem:\t    1000 kB\nVmSwap:\t     250 kB\n",
                31_000 + file
            )
        };
        assert!((own_memory_mb(&status(18_000))? - 32.0).abs() < 1e-9);
        assert!((own_memory_mb(&status(23_000))? - 32.0).abs() < 1e-9);
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn only_an_ended_process_may_have_no_memory() -> anyhow::Result<()> {
        assert!(own_memory_mb("Name:\tez\nState:\tZ (zombie)\n")?.abs() < f64::EPSILON);
        assert!(own_memory_mb("Name:\tez\nState:\tS (sleeping)\nVmRSS:\t 900 kB\n").is_err());
        Ok(())
    }
}
