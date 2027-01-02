//! Render blocks shared by transcript items and element styles.

use ratatui::style::{Color, Style};

use crate::kit::framed::FrameRow;
use crate::kit::light::Wash;

/// A styled run of text on one row.
pub type Segs = Vec<(String, Style)>;

/// One plain transcript line, optionally on a tinted surface.
#[derive(Debug, Clone)]
pub struct Line {
    /// Styled runs from left to right.
    pub segs: Segs,
    /// Surface tint across the row.
    pub bg: Option<Wash>,
    /// Cells of padding on each side.
    pub pad: u16,
    /// Cell where a row surface starts, after any indent.
    pub from: u16,
}

/// One framed pane: hairline edge, optional tint and top title.
#[derive(Debug, Clone)]
pub struct FrameBlock {
    /// Hairline colour.
    pub edge: Color,
    /// Interior tint when a row carries no surface of its own.
    pub fill: Option<Wash>,
    /// Top-edge title runs.
    pub title: Segs,
    /// Top-edge right title runs.
    pub right: Segs,
    /// Content rows between the top and bottom edges.
    pub rows: Vec<FrameRow>,
    /// Hue sweeping the bottom rule while running.
    pub sweep: Option<Color>,
}

/// A horizontal rule with optional left and right labels.
#[derive(Debug, Clone)]
pub struct RuleLine {
    /// Segments set into the left of the rule.
    pub left: Segs,
    /// Segments set into the right of the rule.
    pub right: Segs,
}

/// One renderable block in the transcript.
#[derive(Debug, Clone)]
pub enum Block {
    /// A single line.
    Line(Line),
    /// A framed pane spanning several rows.
    Frame(FrameBlock),
    /// A borderless shaded card (e.g. code blocks) with a tinted header band.
    Card(FrameBlock),
    /// A separator rule.
    Rule(RuleLine),
}

impl Block {
    /// Number of terminal rows the block occupies.
    pub fn height(&self) -> usize {
        match self {
            Self::Line(_) | Self::Rule(_) => 1,
            Self::Frame(frame) => frame.rows.len() + 2,
            Self::Card(card) => card.rows.len() + 1,
        }
    }
}

/// Builds a plain line with no surface or padding.
pub fn plain(segs: Segs) -> Block {
    Block::Line(Line {
        segs,
        bg: None,
        pad: 0,
        from: 0,
    })
}
