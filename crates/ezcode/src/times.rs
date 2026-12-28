//! Times in words.

use crate::session::Seconds;

/// How long something took: `48 s`, `8 min`, `2 h 5 min`.
pub fn span(seconds: Seconds) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} min"),
        (_, 0) => format!("{hours} h"),
        (_, _) => format!("{hours} h {minutes} min"),
    }
}

/// A clock that runs: `2:28`, `1:02:28`.
pub fn running(seconds: Seconds) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, rest) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours == 0 {
        format!("{minutes}:{rest:02}")
    } else {
        format!("{hours}:{minutes:02}:{rest:02}")
    }
}

/// How long ago something was, as short as it can be: `now`, `18m`, `3h`, `2d`.
pub fn ago(seconds: Seconds) -> String {
    match seconds {
        ..60 => "now".to_owned(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86_400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::{ago, running, span};

    #[test]
    fn times_are_short() {
        assert_eq!(
            [span(48), span(500), span(7500), span(7200)],
            ["48 s", "8 min", "2 h 5 min", "2 h"]
        );
        assert_eq!([running(148), running(3748)], ["2:28", "1:02:28"]);
        assert_eq!(
            [ago(5), ago(1080), ago(11_000), ago(200_000)],
            ["now", "18m", "3h", "2d"]
        );
    }
}
