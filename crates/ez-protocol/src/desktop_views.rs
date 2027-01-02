//! Wire contracts for crew members, look packs, and side-panel widgets shared by `ez-server` and windows.

use serde::{Deserialize, Serialize};

pub use crate::crew_wire::{
    CrewAsk, CrewChatMessageRow, CrewChatRow, CrewMeetingRow, CrewMemberDraft, CrewMemberRow, CrewNews, CrewPlace,
    CrewRoleRow, CrewScheduleRow, MeetingActionRow,
};

/// What a window asks the server about look packs of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LooksAsk {
    /// Discover user and project look packs and resolve their `here` state.
    List,
    /// Validate and register a custom look image file via `ez-looks`, optionally assigning it to a member.
    SetCustomLook {
        /// Slug for the custom look pack.
        slug: String,
        /// Display title for the look.
        title: String,
        /// Local image file path to validate and copy into the pack folder.
        file_path: String,
        /// Optional crew member slug whose `mine.jsonc` look override should point to this pack.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member_slug: Option<String>,
    },
}

/// Where a look pack lives on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookPackPlace {
    /// Built-in default pack.
    Builtin,
    /// Personal pack under `~/.config/ezcode/packs/`.
    User,
    /// Project pack under `<project>/.ez/packs/`.
    Project,
}

/// One resolved look entry inside a pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookEntryRow {
    /// Look id inside `pack.json`.
    pub id: String,
    /// Display name of the look.
    pub name: String,
    /// Kind of look (`picture`, `sheet`, `model`, or `soft`).
    pub kind: String,
    /// State key matched when resolving `here`.
    pub resolved_state: String,
}

/// Summary row for one validated look pack discovered by `ez-looks`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookPackRow {
    /// Pack slug.
    pub name: String,
    /// Display title.
    pub title: String,
    /// Short description, if provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// Author name, if provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// License string from `pack.json`.
    pub license: String,
    /// Scope where the pack was found.
    pub place: LookPackPlace,
    /// Resolved look entries provided by this pack.
    #[serde(default)]
    pub looks: Vec<LookEntryRow>,
    /// True when the pack includes a validated background asset.
    pub has_background: bool,
}

/// News about the look packs of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LooksNews {
    /// Discovered look packs and any non-fatal validation errors.
    List {
        /// Validated packs sorted by name.
        packs: Vec<LookPackRow>,
        /// Non-fatal errors reading malformed packs.
        problems: Vec<String>,
    },
    /// Validation and `resolve_state` outcome for a custom look file.
    CustomResolved {
        /// Slug of the custom look pack.
        slug: String,
        /// State matched by `ez_looks::resolve_state` (`here`, etc.) or empty on error.
        resolved_state: String,
        /// Validated asset path inside the pack folder, or empty on error.
        path: String,
        /// Error explanation when validation failed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<String>,
    },
}

/// Session signals sent by a window for zero-cost widget auto-selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSignals {
    /// True once at least one file changed in the session.
    pub has_changes: bool,
    /// True once a plan or to-do list exists.
    pub has_plan: bool,
    /// True once tests ran during the session.
    pub tests_ran: bool,
    /// True when a local background dev server is running.
    pub has_local_server: bool,
    /// True when the current branch has an open pull request.
    pub has_pull_request: bool,
    /// True when crew members exist for the project.
    pub has_active_crew: bool,
}

/// What a window asks the server about widgets for a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetsAsk {
    /// Load widget manifests via `ez-widgets`, run auto-selection, and render declarative form parts.
    Load {
        /// Active session signals used for auto-selection.
        signals: WidgetSignals,
        /// Custom or built-in widget slugs dismissed by the user.
        dismissed: Vec<String>,
    },
}

/// Where a custom widget manifest lives on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetScope {
    /// Pinned globally in `~/.config/ezcode/widgets/`.
    Pinned,
    /// Project widget in `<project>/.ez/widgets/`.
    Project,
    /// Session-scoped widget.
    Session,
}

/// Semantic tone for rendered widget card text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetTone {
    /// Primary foreground ink.
    Ink,
    /// Secondary muted ink.
    Muted,
    /// Accent highlight.
    Accent,
    /// Passing / positive state.
    Good,
    /// Failing / negative state.
    Bad,
}

/// One native primitive inside a rendered custom widget card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WidgetPart {
    /// Large headline figure or title.
    Title {
        /// Text to display.
        text: String,
        /// Colour role.
        tone: WidgetTone,
    },
    /// Labelled progress bar.
    Bar {
        /// Bar label.
        label: String,
        /// Formatted completed value.
        done: String,
        /// Formatted total value.
        total: String,
        /// Completion percentage (`0..=100`).
        percent: u8,
    },
    /// Key-value or checklist row.
    Row {
        /// Left label.
        label: String,
        /// Right value.
        value: String,
        /// Colour role for the value.
        tone: WidgetTone,
    },
    /// Numeric series summary.
    Series {
        /// Formatted sample values.
        points: Vec<String>,
        /// Optional unit suffix.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// Action button declared by the widget.
    Button {
        /// Visible label.
        label: String,
        /// Action id returned when pressed.
        action: String,
    },
}

/// One custom widget manifest loaded and rendered by `ez-widgets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetCardRow {
    /// Widget slug.
    pub slug: String,
    /// Card title from `widget.json`.
    pub name: String,
    /// Short description from `widget.json`.
    pub about: String,
    /// Where the widget was found.
    pub place: WidgetScope,
    /// True when `ez_widgets::select_widgets` chose this widget for the current session.
    pub selected: bool,
    /// Native card primitives rendered by `ez_widgets::render_form`.
    #[serde(default)]
    pub parts: Vec<WidgetPart>,
}

/// News about the widgets of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetsNews {
    /// Loaded widget manifests, auto-selected built-in slugs, and rendered custom cards.
    Loaded {
        /// Built-in widget ids selected by `ez_widgets::select_widgets`.
        selected_builtins: Vec<String>,
        /// Custom widget manifests discovered on disk with rendered card parts.
        custom: Vec<WidgetCardRow>,
        /// Non-fatal errors reading malformed widget manifests.
        problems: Vec<String>,
    },
}
