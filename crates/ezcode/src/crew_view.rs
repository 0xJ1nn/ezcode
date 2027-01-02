//! Navigation section enums and live state structs for Crew, Chats, Meetings, Looks, and Widgets.

use ez_protocol::{CrewChatRow, CrewMeetingRow, CrewMemberRow, CrewRoleRow};
use rune::{El, TextEdit};

use crate::appearance::LooksState;
use crate::crew_sprites::SpriteKind;
use crate::look::Look;
use crate::widgets::WidgetsState;
use crate::window::Window;

/// Width kept for legacy overlay sheet compatibility.
pub const WIDE: f32 = 760.0;

/// Top-level sections on the far-left icon rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    /// Coding sessions, conversation, and right widgets panel.
    #[default]
    Sessions,
    /// Crew members, roles, tags, and activity.
    Crew,
    /// Group chats and structured meetings.
    Chats,
    /// Marketplace, themes, looks, plugins, skills, servers, and hooks.
    Extensions,
    /// Scheduled work and recurring meetings.
    Schedules,
    /// Notes and meeting decisions (memory vault).
    Vault,
    /// Aggregated queue of every waiting approval.
    NeedsYou,
}

/// Active sub-view inside the Crew section.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CrewSub {
    /// 3-column overview grid, inline approval card, and Today lanes.
    #[default]
    Overview,
    /// One member conversation and info panel.
    Member(String),
    /// Live creation form for a new member.
    NewMember,
    /// Roles and tags index.
    RolesAndTags,
    /// Members filtered by a single tag.
    Tag(String),
}

/// Active sub-view inside the Chats section.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ChatsSub {
    /// Persistent multi-member group chat room.
    Room(String),
    /// Live four-phase structured meeting.
    Meeting(String),
    /// Create a new group chat.
    #[default]
    NewChat,
    /// Create a new structured meeting.
    NewMeeting,
}

/// Active sub-view inside the Extensions section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtSub {
    /// Community marketplace preview.
    Marketplace,
    /// Built-in themes, backgrounds, and `ez-looks` packs.
    Themes,
    /// Custom picture look resolver (`ez-looks`).
    OwnLook,
    /// Plugin bundles preview.
    Plugins,
    /// Live skills (`ez-skills`).
    Skills,
    /// Live MCP servers (`ez-ext`).
    #[default]
    Servers,
    /// Live hooks (`ez-ext`).
    Hooks,
}

/// An inline crew approval banner shown in Crew and Needs You views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewPromptAsk {
    /// Member slug who asks.
    pub member: String,
    /// Subtitle line (for example `Iris, for 6 min`).
    pub from: String,
    /// Bold question headline.
    pub title: String,
    /// Monospace command chip.
    pub command: String,
    /// Trailing context after the command (for example `in atlas`).
    pub context: String,
    /// Linked session id + approval number when backed by a live session.
    pub live_session: Option<(String, u64)>,
}

/// Editable fields for the New Member live form.
#[derive(Debug)]
pub struct MemberDraftForm {
    /// Chosen exported 3D sprite preset.
    pub look: SpriteKind,
    /// Member display name.
    pub name: TextEdit,
    /// Role slug or title.
    pub role: TextEdit,
    /// One-line description of what the member does.
    pub does: TextEdit,
    /// Comma-separated tags.
    pub tags: TextEdit,
    /// Optional preferred model (`provider/id`).
    pub model: TextEdit,
    /// Character and instructions body.
    pub character: TextEdit,
    /// Optional schedule expression (for example `weekday 09:00`).
    pub schedule_when: TextEdit,
    /// Optional schedule task prompt.
    pub schedule_task: TextEdit,
}

impl Default for MemberDraftForm {
    fn default() -> Self {
        Self {
            look: SpriteKind::Iris,
            name: TextEdit::default(),
            role: TextEdit::default(),
            does: TextEdit::default(),
            tags: TextEdit::default(),
            model: TextEdit::default(),
            character: TextEdit::default(),
            schedule_when: TextEdit::default(),
            schedule_task: TextEdit::default(),
        }
    }
}

/// Editable state for Group Chats, Meetings, and direct member prompts.
#[derive(Debug, Default)]
pub struct ChatsForm {
    /// Current message composer inside a group chat or member view.
    pub message: TextEdit,
    /// Title for creating a new group chat.
    pub chat_title: TextEdit,
    /// Purpose for creating a new group chat.
    pub chat_purpose: TextEdit,
    /// Question for creating a new meeting.
    pub meeting_question: TextEdit,
    /// Note / decision input when advancing a meeting.
    pub meeting_note: TextEdit,
    /// Action item task input when deciding a meeting.
    pub action_task: TextEdit,
    /// Selected participant slugs in New Chat / New Meeting.
    pub picked: Vec<String>,
}

/// Editable state for `Extensions -> Your own look`.
#[derive(Debug, Default)]
pub struct OwnLookForm {
    /// Custom look name / slug.
    pub name: TextEdit,
    /// Local image file path to validate through `ez-looks`.
    pub path: TextEdit,
    /// Optional target member slug.
    pub member: Option<String>,
    /// Last resolution note returned by `ez-server`.
    pub status: Option<(String, bool)>,
}

/// Combined live desktop view state received from `ez-server` (`ez-crew`, `ez-looks`, `ez-widgets`).
#[derive(Debug, Default)]
pub struct DesktopViews {
    /// Live crew members, roles, chats, and meetings loaded via `ez-crew`.
    pub crew: CrewState,
    /// Live look packs loaded via `ez-looks`.
    pub looks: LooksState,
    /// Live widget manifests and selection state loaded via `ez-widgets`.
    pub widgets: WidgetsState,
    /// Active crew sub-view.
    pub crew_sub: CrewSub,
    /// Active chats sub-view.
    pub chats_sub: ChatsSub,
    /// Active extensions sub-view.
    pub ext_sub: ExtSub,
    /// New member creation form state.
    pub new_member: MemberDraftForm,
    /// Group chat / meeting form state.
    pub chats_form: ChatsForm,
    /// Custom look form state.
    pub own_look: OwnLookForm,
    /// Sample or live inline crew approval asks.
    pub crew_asks: Vec<CrewPromptAsk>,
}

/// Live crew state received from `ez-server` (`UiUpdate::Crew`).
#[derive(Debug, Default)]
pub struct CrewState {
    /// Discovered crew members from `~/.config/ezcode/crew` and `<project>/.ez/crew`.
    pub members: Vec<CrewMemberRow>,
    /// Discovered roles from `roles/<slug>.md`.
    pub roles: Vec<CrewRoleRow>,
    /// Persistent group chat rooms.
    pub chats: Vec<CrewChatRow>,
    /// Structured meetings.
    pub meetings: Vec<CrewMeetingRow>,
    /// Non-fatal problems reported while reading crew files.
    pub problems: Vec<String>,
}

/// Legacy overlay sheet entry point delegating to the unified Crew page view.
pub fn sheet(window: &Window, look: &Look) -> El {
    crate::crew_page::content(window, look)
}
