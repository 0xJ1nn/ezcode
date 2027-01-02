//! Timestamps.

/// Current Unix timestamp in seconds.
pub fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Formats the current UTC Unix timestamp as a deterministic RFC 3339-compatible string.
pub fn rfc3339_now() -> String {
    rfc3339(unix_secs())
}

/// A Unix timestamp in seconds as an RFC 3339-compatible string in UTC.
pub fn rfc3339(secs: u64) -> String {
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let sec = tod % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Current UTC date as `YYYY-MM-DD`.
pub fn today_date() -> String {
    date_from_days(unix_secs() / 86_400)
}

/// UTC date as `YYYY-MM-DD`, counting days since 1970-01-01.
pub fn date_from_days(days: u64) -> String {
    let (year, month, day) = civil_from_days(days as i64);
    format!("{year:04}-{month:02}-{day:02}")
}

// Howard Hinnant's civil_from_days algorithm (public domain).
fn civil_from_days(z: i64) -> (i64, u64, u64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
#[cfg(windows)]
pub fn utc_offset() -> i64 {
    ez_sandbox::win_time::utc_offset_seconds()
}

/// Seconds the local time is ahead of UTC, as the system's own `date` knows it.
#[cfg(not(windows))]
pub fn utc_offset() -> i64 {
    let output = std::process::Command::new("date").arg("+%z").output();
    let zone = output.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
    let hours_minutes = zone.ok().and_then(|zone| zone.parse::<i64>().ok()).unwrap_or(0);
    (hours_minutes / 100 * 60 + hours_minutes % 100) * 60
}
