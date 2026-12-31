//! Schedule and event-trigger parsing for crew members (`weekday 09:00`, `on: commit`, etc.).

use serde::{Deserialize, Serialize};

/// Events inside ezCODE or git that can wake a crew member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventTrigger {
    /// After a git commit completes.
    Commit,
    /// When a pull request is merged.
    PullRequestMerged,
    /// When tests fail.
    TestFailed,
    /// When a watched file changes.
    FileChanged,
    /// When another crew member sends a message.
    Message,
}

/// Parsed trigger rule for a crew schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScheduleKind {
    /// Fires on specific weekdays (`0 = Mon .. 6 = Sun`) at `(hour, minute)` local time.
    Clock {
        /// Allowed weekdays (`0..=6`, Monday = 0).
        weekdays: Vec<u8>,
        /// Hour in `0..=23`.
        hour: u8,
        /// Minute in `0..=59`.
        minute: u8,
    },
    /// Fires when a workspace event occurs.
    Event(EventTrigger),
}

/// Parses a human-readable schedule expression such as `weekday 09:00`, `friday 16:00`, or `on: commit`.
pub fn parse_schedule(raw: &str) -> Option<ScheduleKind> {
    let lower = raw.trim().to_ascii_lowercase();
    if let Some(event) = lower.strip_prefix("on:") {
        return parse_event(event.trim()).map(ScheduleKind::Event);
    }
    let parts: Vec<&str> = lower.split_whitespace().collect();
    let (days_str, time_str) = match parts.as_slice() {
        [time] => ("daily", *time),
        [days, time] => (*days, *time),
        _ => return None,
    };
    let (h, m) = time_str.split_once(':')?;
    let (hour, minute): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    if hour > 23 || minute > 59 {
        return None;
    }
    let weekdays = match days_str {
        "daily" | "every" | "everyday" => vec![0, 1, 2, 3, 4, 5, 6],
        "weekday" | "weekdays" => vec![0, 1, 2, 3, 4],
        "weekend" | "weekends" => vec![5, 6],
        "mon" | "monday" | "mondays" => vec![0],
        "tue" | "tuesday" | "tuesdays" => vec![1],
        "wed" | "wednesday" | "wednesdays" => vec![2],
        "thu" | "thursday" | "thursdays" => vec![3],
        "fri" | "friday" | "fridays" => vec![4],
        "sat" | "saturday" | "saturdays" => vec![5],
        "sun" | "sunday" | "sundays" => vec![6],
        _ => return None,
    };
    Some(ScheduleKind::Clock { weekdays, hour, minute })
}

fn parse_event(name: &str) -> Option<EventTrigger> {
    match name {
        "commit" | "after commit" | "after each commit" => Some(EventTrigger::Commit),
        "pr merged" | "pull request merged" => Some(EventTrigger::PullRequestMerged),
        "test failed" | "failed test" => Some(EventTrigger::TestFailed),
        "file changed" | "changed file" => Some(EventTrigger::FileChanged),
        "message" => Some(EventTrigger::Message),
        _ => None,
    }
}

/// True when `schedule` matches `event`.
pub fn matches_event(schedule: &ScheduleKind, event: EventTrigger) -> bool {
    matches!(schedule, ScheduleKind::Event(kind) if *kind == event)
}

#[cfg(test)]
mod tests {
    use super::{EventTrigger, ScheduleKind, matches_event, parse_schedule};

    #[test]
    fn parses_weekday_clock_and_event_schedules() {
        assert_eq!(
            parse_schedule("weekday 09:00"),
            Some(ScheduleKind::Clock {
                weekdays: vec![0, 1, 2, 3, 4],
                hour: 9,
                minute: 0
            })
        );
        assert_eq!(
            parse_schedule("Fridays 16:30"),
            Some(ScheduleKind::Clock {
                weekdays: vec![4],
                hour: 16,
                minute: 30
            })
        );
        let ev = parse_schedule("on: pull request merged");
        assert!(
            ev.as_ref()
                .is_some_and(|s| matches_event(s, EventTrigger::PullRequestMerged))
        );
        assert_eq!(parse_schedule("weekday 25:00"), None);
    }
}
