//! What the session list shows of a log, read from as few of its lines as possible.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::UNIX_EPOCH;

use ez_protocol::{Event, parse_event};

use super::SessionSummary;
use super::lock::wait_for_writer;

/// What only the lines a summary needs hold. Reading just those is what keeps a long list fast. Inside a
/// text the quotes would be escaped, so no message can pass for one.
const TOLD: [&str; 3] = [r#""session.started""#, r#""message.user""#, r#""model.switched""#];

pub(super) fn summarize_log(path: &Path) -> Option<SessionSummary> {
    let id = path.file_stem()?.to_string_lossy().into_owned();
    let file = fs::File::open(path).ok()?;
    wait_for_writer(&file);
    let written = file.metadata().and_then(|meta| meta.modified()).ok()?;
    let active_at = written.duration_since(UNIX_EPOCH).map_or(0, |age| age.as_secs());
    let mut cwd = String::new();
    let mut model = String::new();
    let mut started_at = String::new();
    let mut title = String::new();
    let mut turns = 0_u64;
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if !TOLD.iter().any(|kind| line.contains(kind)) {
            continue;
        }
        let Ok(event) = parse_event(line.trim()) else {
            continue;
        };
        match event {
            Event::SessionStarted {
                cwd: c, model: m, at, ..
            } => {
                cwd = c;
                model = format!("{}/{}", m.provider, m.id);
                started_at = at;
            }
            Event::ModelSwitched { model: m, .. } => model = format!("{}/{}", m.provider, m.id),
            Event::MessageUser { text, .. } => {
                turns += 1;
                if title.is_empty() {
                    title = text.lines().next().unwrap_or("session").chars().take(48).collect();
                }
            }
            Event::ThinkingDelta { .. }
            | Event::MessageDelta { .. }
            | Event::MessageDone { .. }
            | Event::ReplyKept { .. }
            | Event::Status { .. }
            | Event::ToolCall { .. }
            | Event::ToolResultEvent { .. }
            | Event::CodeErrors { .. }
            | Event::SessionError { .. }
            | Event::SessionRetrying { .. }
            | Event::TurnStopped { .. }
            | Event::SessionRewound { .. }
            | Event::SessionCompacted { .. }
            | Event::ModelSteppedIn { .. }
            | Event::PlanChanged { .. }
            | Event::FilesChanged { .. } => {}
        }
    }
    if title.is_empty() {
        title = id.clone();
    }
    Some(SessionSummary {
        id,
        title,
        cwd,
        model,
        started_at,
        turns,
        active_at,
        path: path.to_path_buf(),
    })
}
