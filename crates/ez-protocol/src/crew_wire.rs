//! Wire contracts for crew members, roles, group chats, and structured meetings shared across surfaces.

use serde::{Deserialize, Serialize};

/// What a window asks the server about crew members, chats, and meetings of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrewAsk {
    /// List user and project crew members, roles, group chats, and meetings.
    List,
    /// Create or update a crew member (`member.md`) and reload the crew list.
    SaveMember(Box<CrewMemberDraft>),
    /// Create a persistent group chat room.
    CreateChat {
        /// Display title of the room.
        title: String,
        /// Short purpose line.
        purpose: String,
        /// Initial participating member slugs.
        members: Vec<String>,
        /// Optional tag subscriptions (without `#`).
        #[serde(default)]
        tags: Vec<String>,
    },
    /// Send a message to a group chat room, persisting via `MessageStore` and resolving `@`/`#` mentions.
    SendChat {
        /// Target chat slug.
        chat_id: String,
        /// Sender identifier (for example `you` or a member slug).
        from: String,
        /// Plain text message body.
        body: String,
    },
    /// Create a new structured meeting starting in the `alone` phase.
    CreateMeeting {
        /// Single question to decide.
        question: String,
        /// Participating member slugs.
        members: Vec<String>,
        /// Chair slug leading phases 2 and 3.
        chair: String,
    },
    /// Submit a blind view or advance a meeting toward a decision and action items.
    AdvanceMeeting {
        /// Target meeting id.
        meeting_id: String,
        /// Member slug submitting a blind view in phase 1, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member: Option<String>,
        /// View text or discussion note.
        #[serde(default)]
        note: String,
        /// Final decision text when closing into `decision` / `action_items`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decision: Option<String>,
        /// Concrete follow-up tasks when recording a decision.
        #[serde(default)]
        action_items: Vec<MeetingActionRow>,
    },
    /// Start a real coding session from a recorded meeting action item.
    StartActionSession {
        /// Source meeting id.
        meeting_id: String,
        /// Index into `action_items`.
        action_index: usize,
    },
}

/// Editable fields sent by a window when creating or saving a crew member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMemberDraft {
    /// Folder slug (lowercase alphanumeric and `-`).
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Optional role slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// One-line description of what the member does.
    #[serde(default)]
    pub does: String,
    /// Freeform tags without `#`.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Preferred model (`provider/id`), if pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Look pack reference (`jelly/iris`, `mine/cat`, etc.), if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Character and working instructions body.
    #[serde(default)]
    pub character: String,
    /// Attached schedules.
    #[serde(default)]
    pub schedules: Vec<CrewScheduleRow>,
    /// Target scope (`user` or `project`).
    pub place: CrewPlace,
}

/// Where a crew member lives on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CrewPlace {
    /// Personal crew member under `~/.config/ezcode/crew/`.
    User,
    /// Project crew member under `<project>/.ez/crew/`.
    Project,
}

/// One schedule entry attached to a crew member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewScheduleRow {
    /// Raw schedule expression (for example `weekday 09:00` or `on: pull request merged`).
    pub when: String,
    /// Task prompt run when the trigger fires.
    pub task: String,
    /// Whether this schedule is enabled.
    pub enabled: bool,
    /// True when `ez-crew` parsed the schedule expression cleanly.
    pub valid: bool,
}

/// Summary row for one crew member loaded by `ez-crew`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMemberRow {
    /// Folder slug.
    pub slug: String,
    /// Display name (after `mine.jsonc` overrides).
    pub name: String,
    /// Optional role slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Resolved role title from `roles/<slug>.md`, if present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_title: Option<String>,
    /// One-line description of what the member does.
    pub does: String,
    /// Freeform tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Preferred model (`provider/id`), if pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Look pack reference (`pack/id`), if set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Scope where the member was found.
    pub place: CrewPlace,
    /// Current status label (`ready`, `scheduled`, `working`, or `needs_you`).
    pub status: String,
    /// Schedules attached to this member.
    #[serde(default)]
    pub schedules: Vec<CrewScheduleRow>,
    /// Character and working instructions body from `member.md`.
    #[serde(default)]
    pub character: String,
    /// Persistent notes from `notes.md`.
    #[serde(default)]
    pub notes: String,
    /// Allowed command/tool rules for this member.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Denied command/tool rules for this member.
    #[serde(default)]
    pub deny: Vec<String>,
    /// Assigned skills.
    #[serde(default)]
    pub skills: Vec<String>,
    /// Assigned MCP tools.
    #[serde(default)]
    pub tools: Vec<String>,
}

/// Summary row for one crew role loaded from `roles/<slug>.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewRoleRow {
    /// Role file slug.
    pub slug: String,
    /// Display title.
    pub name: String,
    /// Lifecycle place (`build`, `test`, `check`, `docs`, `release`, `none`).
    pub place: String,
    /// Short summary or instructions.
    #[serde(default)]
    pub instructions: String,
    /// Allowed rules attached to the role.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Denied rules attached to the role.
    #[serde(default)]
    pub deny: Vec<String>,
}

/// One persisted message inside a crew group chat room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewChatMessageRow {
    /// Monotonic persisted message id.
    pub id: u64,
    /// Sender slug or `you`.
    pub from: String,
    /// Recipient room or member slug.
    pub to: String,
    /// Message text body.
    pub body: String,
    /// RFC 3339 or short display timestamp.
    pub at: String,
    /// Member slugs resolved from `@member`, `@role`, or `#tag` tokens.
    #[serde(default)]
    pub mentions: Vec<String>,
    /// True when sender carried untrusted external context.
    #[serde(default)]
    pub untrusted: bool,
}

/// Persistent multi-member group chat room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewChatRow {
    /// Room slug.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Short purpose line.
    pub purpose: String,
    /// Member slugs participating in this room.
    #[serde(default)]
    pub members: Vec<String>,
    /// Tag subscriptions.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Persisted messages for this room.
    #[serde(default)]
    pub messages: Vec<CrewChatMessageRow>,
}

/// One owned action item produced by a meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingActionRow {
    /// Owner member slug.
    pub owner: String,
    /// Concrete follow-up task.
    pub task: String,
}

/// Live or completed four-phase structured meeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewMeetingRow {
    /// Unique meeting id.
    pub id: String,
    /// Question being decided.
    pub question: String,
    /// Participating member slugs.
    #[serde(default)]
    pub members: Vec<String>,
    /// Chair slug.
    pub chair: String,
    /// Phase (`alone`, `differences`, `decision`, `action_items`).
    pub phase: String,
    /// Blind views collected in phase 1 as `(member_slug, view)`.
    #[serde(default)]
    pub views: Vec<(String, String)>,
    /// Final decision text once decided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// Reasons supporting the decision.
    #[serde(default)]
    pub reasons: Vec<String>,
    /// Dissenting views recorded.
    #[serde(default)]
    pub dissent: Vec<String>,
    /// Owned follow-up tasks.
    #[serde(default)]
    pub action_items: Vec<MeetingActionRow>,
    /// Vault markdown summary rendered by `ez-crew`.
    #[serde(default)]
    pub vault_markdown: String,
}

/// News about the crew members, roles, chats, and meetings of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrewNews {
    /// Discovered crew members, roles, group chats, meetings, and any non-fatal loading errors.
    List {
        /// Crew members sorted by slug.
        members: Vec<CrewMemberRow>,
        /// Loaded role definitions sorted by slug.
        #[serde(default)]
        roles: Vec<CrewRoleRow>,
        /// Persisted group chat rooms with their messages.
        #[serde(default)]
        chats: Vec<CrewChatRow>,
        /// Persisted structured meetings.
        #[serde(default)]
        meetings: Vec<CrewMeetingRow>,
        /// Non-fatal errors reading malformed files.
        problems: Vec<String>,
    },
    /// Confirmation that a session was started from a meeting action item.
    ActionSessionStarted {
        /// Session id opened on the server.
        session_id: String,
        /// Source meeting id.
        meeting_id: String,
        /// Owner member slug.
        owner: String,
        /// Task prompt sent to the session.
        task: String,
    },
}
