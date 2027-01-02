//! Live `ez-crew` persistence for group chats, `MessageStore` + `resolve_mentions`, and four-phase meetings.

use std::fs;
use std::path::{Path, PathBuf};

use ez_crew::{
    GroupChat, Meeting, MeetingPhase, MeetingResult, Member, MessageKind, MessageStore, TurnPolicy, resolve_mentions,
};
use ez_protocol::{CrewChatMessageRow, CrewChatRow, CrewMeetingRow, MeetingActionRow};

use super::crew::sanitize_slug;

fn chats_path(project_root: &Path) -> PathBuf {
    project_root.join(".ez").join("crew").join("chats.json")
}

fn messages_path(project_root: &Path) -> PathBuf {
    project_root.join(".ez").join("crew").join("messages.jsonl")
}

fn meetings_path(project_root: &Path) -> PathBuf {
    project_root.join(".ez").join("crew").join("meetings.json")
}

/// Creates or updates a persistent group chat room.
pub(super) fn create_chat(
    project_root: &Path,
    title: String,
    purpose: String,
    members: Vec<String>,
    tags: Vec<String>,
) -> Result<(), String> {
    let id = sanitize_slug(&title);
    if id.is_empty() {
        return Err("chat title cannot be empty".to_owned());
    }
    let path = chats_path(project_root);
    let mut chats: Vec<GroupChat> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Some(existing) = chats.iter_mut().find(|c| c.id == id) {
        existing.title = title;
        existing.purpose = purpose;
        existing.members = members;
        existing.tags = tags;
    } else {
        chats.push(GroupChat {
            id,
            title,
            purpose,
            members,
            tags,
            policy: TurnPolicy::HasSomethingToAdd,
            without_user: true,
        });
    }
    write_json(&path, &chats)
}

/// Persists a message into `MessageStore`.
pub(super) fn send_chat_message(project_root: &Path, chat_id: &str, from: &str, body: &str) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err("chat message cannot be empty".to_owned());
    }
    let mut store = MessageStore::open(messages_path(project_root)).map_err(|e| e.to_string())?;
    store
        .send(from, chat_id, MessageKind::Note, body.trim(), false)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Loads all group chats with their persisted messages and resolved `@`/`#` mentions.
pub(super) fn load_chats_with_messages(
    project_root: &Path,
    members: &[Member],
    problems: &mut Vec<String>,
) -> Vec<CrewChatRow> {
    let chats: Vec<GroupChat> = fs::read_to_string(chats_path(project_root))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let store = match MessageStore::open(messages_path(project_root)) {
        Ok(store) => Some(store),
        Err(err) => {
            problems.push(err.to_string());
            None
        }
    };
    chats
        .into_iter()
        .map(|chat| {
            let messages = store
                .as_ref()
                .map(|s| {
                    s.all()
                        .iter()
                        .filter(|m| m.to == chat.id)
                        .map(|m| CrewChatMessageRow {
                            id: m.id,
                            from: m.from.clone(),
                            to: m.to.clone(),
                            body: m.body.clone(),
                            at: m.at.clone(),
                            mentions: resolve_mentions(&m.body, members),
                            untrusted: m.untrusted,
                        })
                        .collect()
                })
                .unwrap_or_default();
            CrewChatRow {
                id: chat.id,
                title: chat.title,
                purpose: chat.purpose,
                members: chat.members,
                tags: chat.tags,
                messages,
            }
        })
        .collect()
}

/// Starts a new four-phase meeting in `Alone`.
pub(super) fn create_meeting(
    project_root: &Path,
    question: String,
    members: Vec<String>,
    chair: String,
) -> Result<(), String> {
    if question.trim().is_empty() {
        return Err("meeting question cannot be empty".to_owned());
    }
    let path = meetings_path(project_root);
    let mut meetings = load_meetings(project_root, &mut Vec::new());
    let id = format!("m-{}", meetings.len() + 1);
    let lead = if chair.trim().is_empty() {
        members.first().cloned().unwrap_or_else(|| "you".to_owned())
    } else {
        chair
    };
    meetings.push(Meeting::start(id, question.trim(), members, lead));
    write_json(&path, &meetings)
}

/// Submits a blind view or advances a meeting phase and persists `meetings.json`.
pub(super) fn advance_meeting(
    project_root: &Path,
    meeting_id: &str,
    member: Option<String>,
    note: String,
    decision: Option<String>,
    action_items: Vec<MeetingActionRow>,
) -> Result<(), String> {
    let path = meetings_path(project_root);
    let mut meetings = load_meetings(project_root, &mut Vec::new());
    let Some(meeting) = meetings.iter_mut().find(|m| m.id == meeting_id) else {
        return Err(format!("meeting `{meeting_id}` not found"));
    };
    match meeting.phase {
        MeetingPhase::Alone => {
            if let Some(slug) = member.filter(|s| !s.trim().is_empty()) {
                meeting.submit_view(slug, note);
            } else {
                meeting.phase = MeetingPhase::Differences;
            }
        }
        MeetingPhase::Differences => {
            if let Some(text) = decision.filter(|s| !s.trim().is_empty()) {
                record_decision(meeting, text, note, action_items);
            } else {
                meeting.phase = MeetingPhase::Decision;
            }
        }
        MeetingPhase::Decision => {
            let text = decision.filter(|s| !s.trim().is_empty()).unwrap_or(note);
            record_decision(meeting, text, String::new(), action_items);
        }
        MeetingPhase::ActionItems => {
            if !action_items.is_empty()
                && let Some(res) = &mut meeting.result
            {
                res.action_items
                    .extend(action_items.into_iter().map(|a| ez_crew::meetings::ActionItem {
                        owner: a.owner,
                        task: a.task,
                    }));
            }
        }
    }
    write_json(&path, &meetings)
}

/// Loads all meetings formatted as protocol rows.
pub(super) fn load_meeting_rows(project_root: &Path, problems: &mut Vec<String>) -> Vec<CrewMeetingRow> {
    load_meetings(project_root, problems)
        .into_iter()
        .map(meeting_row)
        .collect()
}

/// Looks up one action item `(owner, task)` by meeting id and index.
pub(super) fn find_meeting_action(project_root: &Path, meeting_id: &str, index: usize) -> Option<(String, String)> {
    let meetings = load_meetings(project_root, &mut Vec::new());
    let meeting = meetings.into_iter().find(|m| m.id == meeting_id)?;
    let item = meeting.result?.action_items.get(index)?.clone();
    Some((item.owner, item.task))
}

fn record_decision(meeting: &mut Meeting, decision: String, reason: String, items: Vec<MeetingActionRow>) {
    let action_items: Vec<ez_crew::meetings::ActionItem> = items
        .into_iter()
        .map(|a| ez_crew::meetings::ActionItem {
            owner: a.owner,
            task: a.task,
        })
        .collect();
    let reasons = if reason.trim().is_empty() {
        Vec::new()
    } else {
        vec![reason]
    };
    meeting.phase = if action_items.is_empty() {
        MeetingPhase::Decision
    } else {
        MeetingPhase::ActionItems
    };
    meeting.result = Some(MeetingResult {
        decision,
        reasons,
        dissent: Vec::new(),
        action_items,
        needs_user: false,
    });
}

fn load_meetings(project_root: &Path, problems: &mut Vec<String>) -> Vec<Meeting> {
    let path = meetings_path(project_root);
    if !path.is_file() {
        return Vec::new();
    }
    match fs::read_to_string(&path).and_then(|raw| serde_json::from_str::<Vec<Meeting>>(&raw).map_err(Into::into)) {
        Ok(list) => list,
        Err(err) => {
            problems.push(format!("meetings.json: {err}"));
            Vec::new()
        }
    }
}

fn meeting_row(meeting: Meeting) -> CrewMeetingRow {
    let phase = match meeting.phase {
        MeetingPhase::Alone => "alone",
        MeetingPhase::Differences => "differences",
        MeetingPhase::Decision => "decision",
        MeetingPhase::ActionItems => "action_items",
    };
    let vault_markdown = meeting.to_vault_markdown();
    let views = meeting.blind_views.into_iter().collect();
    let (decision, reasons, dissent, action_items) = match meeting.result {
        Some(res) => (
            Some(res.decision),
            res.reasons,
            res.dissent,
            res.action_items
                .into_iter()
                .map(|a| MeetingActionRow {
                    owner: a.owner,
                    task: a.task,
                })
                .collect(),
        ),
        None => (None, Vec::new(), Vec::new(), Vec::new()),
    };
    CrewMeetingRow {
        id: meeting.id,
        question: meeting.question,
        members: meeting.members,
        chair: meeting.chair,
        phase: phase.to_owned(),
        views,
        decision,
        reasons,
        dissent,
        action_items,
        vault_markdown,
    }
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}
