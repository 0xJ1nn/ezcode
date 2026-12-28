use super::*;

fn record(
    timestamp: &str,
    session: &str,
    provider: &str,
    model: &str,
    input: u64,
    output: u64,
    read: u64,
) -> UsageRecord {
    UsageRecord {
        timestamp: timestamp.to_owned(),
        session_id: session.to_owned(),
        provider: provider.to_owned(),
        model: model.to_owned(),
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: read,
        cache_write_tokens: 4,
    }
}

#[test]
fn a_record_serializes_to_one_json_line_and_reads_back() {
    let usage = TokenUsage {
        input_tokens: 10,
        output_tokens: 5,
        cache_read_tokens: 2,
        cache_write_tokens: 3,
    };
    let record = UsageRecord::turn("s-1", "lab", "scripted", usage, "2026-12-27T10:00:00Z".to_owned());
    let line = serde_json::to_string(&record).unwrap_or_default();
    for key in [
        "\"timestamp\"",
        "\"session_id\"",
        "\"provider\"",
        "\"model\"",
        "\"input_tokens\"",
        "\"output_tokens\"",
        "\"cache_read_tokens\"",
        "\"cache_write_tokens\"",
    ] {
        assert!(line.contains(key), "{line}");
    }
    assert_eq!(serde_json::from_str::<UsageRecord>(&line).ok(), Some(record));
}

#[test]
fn reading_skips_missing_files_blank_lines_and_malformed_lines() {
    let dir = std::env::temp_dir().join(format!("ez-usage-read-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let path = dir.join("usage.jsonl");
    assert!(read(&path).is_empty());
    let good = record("2026-12-27T10:00:00Z", "s-1", "lab", "scripted", 10, 5, 2);
    let text = format!(
        "{}\n\nnot json\n{{\"timestamp\": 1}}\n{{}}\n",
        serde_json::to_string(&good).unwrap_or_default()
    );
    assert!(fs::create_dir_all(&dir).is_ok());
    assert!(fs::write(&path, text).is_ok());
    assert_eq!(read(&path), vec![good]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn summary_aggregates_today_by_day_and_model() {
    let records = [
        record("2026-12-27T10:00:00Z", "s-1", "lab", "a", 10, 5, 2),
        record("2026-12-27T11:00:00Z", "s-1", "lab", "a", 1, 1, 0),
        record("2026-12-27T12:00:00Z", "s-2", "lab", "b", 20, 3, 1),
        record("2026-12-26T12:00:00Z", "s-1", "ogo", "c", 7, 2, 0),
        record("2026-12-20T12:00:00Z", "s-3", "lab", "a", 100, 100, 0),
    ];
    let summary = summarize_at(&records, 7, "2026-12-27");
    assert_eq!(
        summary.today,
        TodayUsage {
            input_tokens: 31,
            output_tokens: 9,
            cache_read_tokens: 3,
            total_tokens: 43,
            sessions: 2,
            prompts: 3,
        }
    );
    assert_eq!(
        summary.by_day,
        vec![
            DayUsage {
                date: "2026-12-26".to_owned(),
                total_tokens: 9,
                prompts: 1,
            },
            DayUsage {
                date: "2026-12-27".to_owned(),
                total_tokens: 43,
                prompts: 3,
            },
        ],
        "the 20th is outside the seven-day window"
    );
    let models: Vec<(&str, u64)> = summary
        .by_model
        .iter()
        .map(|model| (model.model.as_str(), model.total_tokens))
        .collect();
    assert_eq!(models, vec![("b", 24), ("a", 19), ("c", 9)]);
}

#[test]
fn a_turn_two_models_answered_is_one_turn() {
    let records = [
        record("2026-12-27T10:00:00Z", "s-1", "lab", "a", 10, 5, 2),
        record("2026-12-27T10:00:00Z", "s-1", "lab", "b", 1, 1, 0),
        record("2026-12-27T10:00:00Z", "s-2", "lab", "b", 1, 1, 0),
    ];
    let summary = summarize_at(&records, 7, "2026-12-27");
    assert_eq!(summary.today.prompts, 2);
    assert_eq!(summary.by_day.iter().map(|day| day.prompts).sum::<u64>(), 2);
    assert_eq!(summary.by_model.len(), 2);
}

#[test]
fn summary_window_limits_the_days_and_models() {
    let records = [
        record("2026-12-27T10:00:00Z", "s-1", "lab", "a", 10, 5, 2),
        record("2026-12-26T10:00:00Z", "s-1", "lab", "a", 1, 1, 0),
        record("2026-12-25T10:00:00Z", "s-1", "lab", "b", 2, 2, 0),
    ];
    let two = summarize_at(&records, 2, "2026-12-27");
    assert_eq!(two.today.total_tokens, 17);
    let dates: Vec<&str> = two.by_day.iter().map(|day| day.date.as_str()).collect();
    assert_eq!(dates, ["2026-12-26", "2026-12-27"]);
    assert_eq!(two.by_model.len(), 1);
    assert_eq!(two.by_model[0].model, "a");
    assert_eq!(two.by_model[0].total_tokens, 19);
}

#[test]
fn append_creates_the_folder_and_writes_one_json_line_per_record() {
    let dir = std::env::temp_dir().join(format!("ez-usage-append-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let path = dir.join("nested").join("usage.jsonl");
    let first = record("2026-12-27T10:00:00Z", "s-1", "lab", "a", 1, 2, 3);
    let second = record("2026-12-27T11:00:00Z", "s-2", "lab", "b", 4, 5, 6);
    assert!(append(&path, &first).is_ok());
    assert!(append(&path, &second).is_ok());
    let text = fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.lines().all(|line| line.starts_with('{') && line.ends_with('}')));
    assert_eq!(read(&path), vec![first, second]);
    let _ = fs::remove_dir_all(&dir);
}
