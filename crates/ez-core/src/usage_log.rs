//! The local token usage log and the summaries the `usage` command prints.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use ez_protocol::TokenUsage;
use serde::{Deserialize, Serialize};

use crate::clock;

/// One completed turn's token usage, stored as one line of `usage.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRecord {
    /// When the turn finished, as an RFC 3339 UTC timestamp.
    pub timestamp: String,
    /// The session the turn belonged to.
    pub session_id: String,
    /// The provider that served the model.
    pub provider: String,
    /// The model that answered.
    pub model: String,
    /// Tokens the model read without the cache.
    pub input_tokens: u64,
    /// Tokens the model wrote.
    pub output_tokens: u64,
    /// Input tokens served from the prompt cache.
    pub cache_read_tokens: u64,
    /// Input tokens written to the prompt cache.
    pub cache_write_tokens: u64,
}

impl UsageRecord {
    /// Builds one record for a turn.
    pub fn turn(session_id: &str, provider: &str, model: &str, usage: TokenUsage, timestamp: String) -> Self {
        Self {
            timestamp,
            session_id: session_id.to_owned(),
            provider: provider.to_owned(),
            model: model.to_owned(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cache_read_tokens: usage.cache_read_tokens,
            cache_write_tokens: usage.cache_write_tokens,
        }
    }

    fn total(&self) -> u64 {
        total(self.input_tokens, self.output_tokens, self.cache_read_tokens)
    }
}

fn total(input: u64, output: u64, cache_read: u64) -> u64 {
    input.saturating_add(output).saturating_add(cache_read)
}

/// Where the usage log lives: `$XDG_DATA_HOME/ezcode/usage.jsonl`, or under `~/.local/share`.
pub fn default_path() -> Option<PathBuf> {
    Some(ez_protocol::home::data_dir()?.join("ezcode").join("usage.jsonl"))
}

/// Appends one record to a usage log as a single JSON line.
pub fn append(path: &Path, record: &UsageRecord) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_string(record).map_err(std::io::Error::other)?;
    line.push('\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())
}

/// Appends a record to the default log. A failure is ignored so it never interrupts a turn.
pub fn record(record: &UsageRecord) {
    if let Some(path) = default_path() {
        let _ = append(&path, record);
    }
}

/// Reads every valid record from a usage log. A missing file is empty and malformed lines are skipped.
pub fn read(path: &Path) -> Vec<UsageRecord> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            serde_json::from_str::<UsageRecord>(line).ok()
        })
        .collect()
}

/// What was used today.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayUsage {
    /// Input tokens, without the cache.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read_tokens: u64,
    /// All tokens counted this day.
    pub total_tokens: u64,
    /// Distinct sessions with a prompt today.
    pub sessions: u64,
    /// Completed turns today.
    pub prompts: u64,
}

/// One day in the selected window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayUsage {
    /// UTC date as `YYYY-MM-DD`.
    pub date: String,
    /// All tokens counted that day.
    pub total_tokens: u64,
    /// Completed turns that day.
    pub prompts: u64,
}

/// One model in the selected window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelUsage {
    /// Provider that served the model.
    pub provider: String,
    /// Model identifier.
    pub model: String,
    /// Input tokens, without the cache.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Input tokens read from the prompt cache.
    pub cache_read_tokens: u64,
    /// All tokens counted for this model.
    pub total_tokens: u64,
}

/// The answer of `ez usage --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSummary {
    /// Usage for the current UTC day.
    pub today: TodayUsage,
    /// Usage per UTC day in the window, oldest first.
    pub by_day: Vec<DayUsage>,
    /// Usage per model in the window.
    pub by_model: Vec<ModelUsage>,
}

/// Summarizes the records of the last `days` days, ending today.
pub fn summarize(records: &[UsageRecord], days: u32) -> UsageSummary {
    summarize_at(records, days, &clock::today_date())
}

fn summarize_at(records: &[UsageRecord], days: u32, today: &str) -> UsageSummary {
    let Some(today_day) = parse_date(today) else {
        return UsageSummary {
            today: TodayUsage::default(),
            by_day: Vec::new(),
            by_model: Vec::new(),
        };
    };
    let cutoff = today_day - i64::from(days.max(1)) + 1;
    let mut summary = UsageSummary {
        today: TodayUsage::default(),
        by_day: Vec::new(),
        by_model: Vec::new(),
    };
    let mut sessions = BTreeSet::new();
    let mut days_at: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut models: BTreeMap<(String, String), ModelUsage> = BTreeMap::new();
    let mut last = None;
    for record in records {
        let Some(day) = timestamp_day(&record.timestamp) else {
            continue;
        };
        // A turn that two models answered has a record for each.
        let turn = Some((&record.session_id, &record.timestamp));
        let prompts = u64::from(turn != last);
        last = turn;
        if day == today_day {
            let today = &mut summary.today;
            today.input_tokens = today.input_tokens.saturating_add(record.input_tokens);
            today.output_tokens = today.output_tokens.saturating_add(record.output_tokens);
            today.cache_read_tokens = today.cache_read_tokens.saturating_add(record.cache_read_tokens);
            today.total_tokens = today.total_tokens.saturating_add(record.total());
            today.prompts = today.prompts.saturating_add(prompts);
            sessions.insert(record.session_id.clone());
        }
        if day < cutoff || day > today_day {
            continue;
        }
        let date = clock::date_from_days(day as u64);
        let entry = days_at.entry(date).or_default();
        entry.0 = entry.0.saturating_add(record.total());
        entry.1 += prompts;
        let model = models
            .entry((record.provider.clone(), record.model.clone()))
            .or_insert_with(|| ModelUsage {
                provider: record.provider.clone(),
                model: record.model.clone(),
                input_tokens: 0,
                output_tokens: 0,
                cache_read_tokens: 0,
                total_tokens: 0,
            });
        model.input_tokens = model.input_tokens.saturating_add(record.input_tokens);
        model.output_tokens = model.output_tokens.saturating_add(record.output_tokens);
        model.cache_read_tokens = model.cache_read_tokens.saturating_add(record.cache_read_tokens);
        model.total_tokens = model.total_tokens.saturating_add(record.total());
    }
    summary.today.sessions = sessions.len() as u64;
    summary.by_day = days_at
        .into_iter()
        .map(|(date, (total_tokens, prompts))| DayUsage {
            date,
            total_tokens,
            prompts,
        })
        .collect();
    summary.by_model = models.into_values().collect();
    summary.by_model.sort_by(|a, b| {
        b.total_tokens
            .cmp(&a.total_tokens)
            .then_with(|| a.provider.cmp(&b.provider))
            .then_with(|| a.model.cmp(&b.model))
    });
    summary
}

fn timestamp_day(timestamp: &str) -> Option<i64> {
    let date = timestamp.get(..10)?;
    parse_date(date)
}

pub(crate) fn parse_date(date: &str) -> Option<i64> {
    let bytes = date.as_bytes();
    if date.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = date[0..4].parse().ok()?;
    let month: i64 = date[5..7].parse().ok()?;
    let day: i64 = date[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month as u64, day as u64))
}

// Howard Hinnant's days_from_civil algorithm (public domain).
fn days_from_civil(year: i64, month: u64, day: u64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = (year - era * 400) as u64;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(test)]
mod tests;
