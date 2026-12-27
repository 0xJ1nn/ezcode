//! The computer's timezone offset from UTC.

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
#[cfg(windows)]
pub(crate) fn utc_offset() -> i64 {
    ez_sandbox::win_time::utc_offset_seconds()
}

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
#[cfg(not(windows))]
pub(crate) fn utc_offset() -> i64 {
    let output = std::process::Command::new("date").arg("+%z").output();
    let zone = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let hours_minutes = zone.ok().and_then(|zone| zone.parse::<i64>().ok()).unwrap_or(0);
    (hours_minutes / 100 * 60 + hours_minutes % 100) * 60
}
