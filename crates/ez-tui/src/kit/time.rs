//! Times of day and ages, in words short enough for a list.

const DAY: u64 = 86_400;
const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The time of day, as `14:02:52`. Empty when the time is not known.
pub fn time_of_day(unix: u64, utc_offset: i64) -> String {
    if unix == 0 {
        return String::new();
    }
    let secs = local(unix, utc_offset) % DAY;
    format!("{:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

/// How long ago something happened: `4m`, then `3h`, then the weekday, then `9 Dec`
/// (or `Dec 2025` for a day in an earlier year).
pub fn age(unix: u64, now: u64, utc_offset: i64) -> String {
    if unix == 0 || now == 0 {
        return String::new();
    }
    let passed = now.saturating_sub(unix);
    let day = local(unix, utc_offset) / DAY;
    let now_day = local(now, utc_offset) / DAY;
    match passed {
        0..60 => "now".to_owned(),
        60..3600 => format!("{}m", passed / 60),
        3600..DAY => format!("{}h", passed / 3600),
        _ if now_day < day + 7 => WEEKDAYS[(day % 7) as usize].to_owned(),
        _ => date(day, now_day),
    }
}

fn local(unix: u64, utc_offset: i64) -> u64 {
    unix.saturating_add_signed(utc_offset)
}

/// Day and month, with the year for a day in an earlier year, after Howard Hinnant's public domain algorithm.
fn date(day: u64, now_day: u64) -> String {
    let (day, month, year) = civil(day);
    let now_year = civil(now_day).2;
    if year < now_year {
        format!("{} {year}", MONTHS[month])
    } else {
        format!("{day} {}", MONTHS[month])
    }
}

fn civil(day: u64) -> (u64, usize, u64) {
    let z = day + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (day, (month - 1) as usize, year)
}

#[cfg(test)]
mod tests {
    use super::{age, time_of_day};

    /// Tuesday 22 December 2026, 14:02:52 UTC.
    const NOW: u64 = 1_797_948_172;

    #[test]
    fn ages_read_like_a_person_says_them() {
        let ago = |secs: u64| age(NOW - secs, NOW, 0);
        assert_eq!(ago(20), "now");
        assert_eq!(ago(4 * 60), "4m");
        assert_eq!(ago(3 * 3600), "3h");
        assert_eq!(ago(86_400), "Mon");
        assert_eq!(ago(13 * 86_400), "9 Dec");
        assert_eq!(ago(300 * 86_400), "25 Feb");
        assert_eq!(age(NOW, 0, 0), "");
    }

    #[test]
    fn earlier_years_show_the_year() {
        let ago = |days: u64| age(NOW - days * 86_400, NOW, 0);
        assert_eq!(ago(356), "Dec 2025");
        assert_eq!(ago(355), "1 Jan");
        assert_eq!(age(1_709_164_800, NOW, 0), "Feb 2024");
    }

    #[test]
    fn the_clock_follows_the_time_zone() {
        assert_eq!(time_of_day(NOW, 0), "14:02:52");
        assert_eq!(time_of_day(NOW, 19_800), "19:32:52");
        assert_eq!(time_of_day(NOW, -54_000), "23:02:52");
        assert_eq!(time_of_day(0, 0), "");
    }
}
