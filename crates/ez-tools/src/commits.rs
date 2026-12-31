//! The commits of a project's branch, for a window that looks back at them.

use std::path::Path;
use std::process::{Command, Stdio};

use ez_protocol::{Commit, Commits};

use crate::git::LOOK_ONLY;

/// How many days are counted, today among them.
const DAYS: u64 = 24 * 7;
/// How many commits are told by name.
const NAMED: usize = 4;
/// The seconds of a day.
const DAY: u64 = 24 * 60 * 60;

/// The commits of the branch `root` is on. There are none outside a repository, or without git.
pub fn commits(root: &Path) -> Commits {
    // Git knows when today began here.
    let midnight = git(root, &["rev-parse", "--since=midnight"]);
    let Some(midnight) = midnight.and_then(|said| said.trim().rsplit('=').next()?.parse::<u64>().ok()) else {
        return Commits::default();
    };
    let ago = |at: u64| midnight.saturating_sub(at).div_ceil(DAY);
    let since = format!("--since={}", midnight.saturating_sub((DAYS - 1) * DAY));
    let mut per_day = vec![0; DAYS as usize];
    let times = git(root, &["log", "--format=%ct", &since]).unwrap_or_default();
    for at in times.lines().filter_map(|line| line.parse().ok()) {
        if let Some(day) = (DAYS - 1).checked_sub(ago(at)) {
            per_day[day as usize] += 1;
        }
    }
    let count = format!("--max-count={NAMED}");
    let date = "--date=format-local:%H:%M%n%a%n%d %b";
    let named = git(root, &["log", &count, date, "--format=%ct%n%cd%n%s"]).unwrap_or_default();
    let lines: Vec<&str> = named.lines().collect();
    let last = lines.as_chunks::<5>().0.iter().map(|one| {
        let when = match one[0].parse().map(ago) {
            Ok(0) => one[1],
            Ok(1..7) => one[2],
            Ok(_) | Err(_) => one[3].trim_start_matches('0'),
        };
        Commit {
            subject: one[4].to_owned(),
            when: when.to_owned(),
        }
    });
    Commits {
        per_day,
        last: last.collect(),
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let said = Command::new("git")
        .args(["-c", "safe.bareRepository=explicit"])
        .args(LOOK_ONLY)
        .args(args)
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // The names of days and months are those of the window.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let is_fine = said.status.success();
    is_fine.then(|| String::from_utf8_lossy(&said.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn run(root: &Path, at: u64, args: &[&str]) {
        let when = format!("{at} +0000");
        let done = Command::new("git")
            .args([
                "-c",
                "user.name=Sam",
                "-c",
                "user.email=sam@example.com",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(root)
            .env("GIT_COMMITTER_DATE", &when)
            .env("GIT_AUTHOR_DATE", &when)
            .output();
        assert!(done.is_ok_and(|done| done.status.success()), "git {args:?}");
    }

    #[test]
    fn counts_the_days_and_names_the_last() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("ez-commits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        assert_eq!(commits(&root), Commits::default());
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        run(&root, now, &["init", "-q"]);
        assert!(commits(&root).last.is_empty());
        let commit = |at: u64, words: &str| run(&root, at, &["commit", "-q", "--allow-empty", "-m", words]);
        commit(now - 400 * DAY, "Long ago");
        commit(now - 30 * DAY, "Last month");
        commit(now - 2 * DAY, "The day before yesterday");
        commit(now, "Two\n\nlines");
        commit(now, "Newest");
        let found = commits(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found.per_day.len(), 168);
        assert_eq!(found.per_day.iter().sum::<u32>(), 4);
        assert_eq!(found.per_day.last(), Some(&2));
        assert_eq!(found.per_day[165], 1);
        let subjects: Vec<&str> = found.last.iter().map(|one| one.subject.as_str()).collect();
        assert_eq!(subjects, ["Newest", "Two", "The day before yesterday", "Last month"]);
        assert!(found.last[0].when.contains(':'));
        assert_eq!(found.last[2].when.len(), 3);
        assert!(found.last[3].when.contains(' '));
        Ok(())
    }
}
