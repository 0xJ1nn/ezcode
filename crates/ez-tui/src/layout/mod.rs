//! Adaptive terminal breakpoints (narrow, medium, wide) honouring user configuration.

use ez_core::LayoutMode;

mod panels;

pub use panels::{LEFT_WIDTH, Panels, RIGHT_WIDTH, Side};

/// Effective screen layout tier derived from terminal width and user config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeTier {
    /// Under 100 columns: transcript and tabs only, compact header.
    Narrow,
    /// 100..=139 columns: tabs on top, transcript plus right sidebar.
    Medium,
    /// 140+ columns: three-column layout (sessions/tasks left, transcript, stage/context right).
    Wide,
}

impl SizeTier {
    /// Resolves the active tier using the design board breakpoints and `LayoutMode` override.
    pub const fn resolve(width: u16, mode: LayoutMode) -> Self {
        match mode {
            LayoutMode::Compact => Self::Narrow,
            LayoutMode::Wide => {
                if width >= 110 {
                    Self::Wide
                } else if width >= 90 {
                    Self::Medium
                } else {
                    Self::Narrow
                }
            }
            LayoutMode::Auto => {
                if width >= 140 {
                    Self::Wide
                } else if width >= 100 {
                    Self::Medium
                } else {
                    Self::Narrow
                }
            }
        }
    }

    /// Label shown in captions and status readouts.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Medium => "medium",
            Self::Wide => "wide",
        }
    }
}
