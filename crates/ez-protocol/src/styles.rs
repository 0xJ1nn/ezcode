//! Element style choices for the terminal UI.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How session tabs above the transcript are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TabsStyle {
    /// Open tab joins its pane.
    Folder,
    /// Open tab is lit, the rest are quiet.
    Blocks,
    /// Lightest; a line under the open one.
    #[default]
    Underline,
    /// Numbered, like tmux.
    Numbers,
    /// Most visible, two rows taller.
    Boxes,
}

/// How the bottom bar under the prompt is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BarStyle {
    /// Each control is a small button.
    Chips,
    /// The mode comes first and in colour.
    Mode,
    /// Quietest; words and dots.
    Words,
    /// A small label over each value.
    Labels,
    /// Set into the edge of the prompt.
    #[default]
    Prompt,
}

/// How token counts, time and cost are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TokensStyle {
    /// Clean single metadata strip with model, speed, cache and cost.
    #[default]
    Line,
    /// Each number in its own colour.
    Chips,
    /// See what was cached, new and written.
    Bar,
    /// The speed as a moving line.
    Trace,
    /// Numbers over labels, easy to scan.
    Ledger,
}

/// How tool calls, edits and searches are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolsStyle {
    /// A frame per step, in its colour.
    Framed,
    /// Dot and branch; least ink, easy to copy.
    #[default]
    Tree,
    /// Filled blocks without lines.
    Cards,
    /// Time, step and result in columns.
    Columns,
    /// The step is a coloured badge.
    Badges,
}

/// How thinking is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingStyle {
    /// Do not show thinking in the transcript.
    Hidden,
    /// One quiet folded line until expanded.
    #[default]
    Compact,
    /// All of it, in grey italic, staying expanded.
    Full,
    /// One line that keeps moving.
    Ticker,
    /// In a frame of its own.
    Framed,
    /// Only the last three lines while thinking, older ones fade.
    Fading,
}

/// One chosen style per terminal element.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StyleChoices {
    /// Session tabs style.
    pub tabs: TabsStyle,
    /// Bottom bar style.
    pub bar: BarStyle,
    /// Token line style.
    pub tokens: TokensStyle,
    /// Tool call style.
    pub tools: ToolsStyle,
    /// Thinking style.
    pub thinking: ThinkingStyle,
}
