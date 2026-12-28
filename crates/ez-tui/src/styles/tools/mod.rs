//! Tool call styles: one plain view struct built from transcript items, one trait per style.

pub mod badges;
pub mod cards;
pub mod columns;
pub mod framed;
mod paint;
pub mod tree;

use ez_protocol::ToolsStyle;

use crate::kit::{Block, DiffLine, DiffRow, diff_rows, fmt_duration};
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, StyleEntry, Styles};
use crate::theme::Hue;

/// Semantic text tone in a tool line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Body text.
    Text,
    /// Bright primary ink.
    Ink,
    /// Bold primary ink.
    InkBold,
    /// Muted text.
    Dim,
    /// Soft secondary text.
    Soft,
    /// Hairline and labels.
    Line,
    /// Accent.
    Acc,
    /// Success.
    Ok,
    /// Warning.
    Warn,
    /// Error.
    Err,
    /// Violet.
    Vio,
    /// Rose.
    Rose,
    /// Cyan.
    Cyan,
    /// Diff addition.
    Add,
    /// Diff deletion.
    Del,
    /// Tool hue.
    Hue,
    /// Dim italic.
    DimItalic,
    /// Dim underlined.
    DimUnderline,
    /// Accent underlined.
    AccUnderline,
    /// Keycap text.
    Key,
}

/// Surface under a tool line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// Card step one.
    S1,
    /// Hue tint.
    Tint(Hue),
    /// Faint hue tint.
    Faint(Hue),
}

/// One line of a tool call body.
#[derive(Debug, Clone)]
pub struct ToolLine {
    /// Text runs with semantic tones.
    pub segs: Vec<(String, Tone)>,
    /// Optional surface under the line.
    pub bg: Option<Surface>,
    /// Whether the last run is code, which a look with light colours.
    pub code: bool,
}

/// How the tool call state mark is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Running spinner.
    Run,
    /// Finished check mark.
    Ok,
    /// Failed cross.
    Fail,
}

/// One tool call as a style sees it.
#[derive(Debug, Clone)]
pub struct ToolView {
    /// Hue of the step.
    pub hue: Hue,
    /// State mark kind.
    pub mark: Mark,
    /// Bold verb.
    pub verb: String,
    /// Argument preview.
    pub arg: String,
    /// Colour for the argument, when it has one.
    pub arg_hue: Option<Hue>,
    /// Added line count, when this is an edit.
    pub add: Option<u32>,
    /// Deleted line count, when this is an edit.
    pub del: Option<u32>,
    /// Short result summary.
    pub result: Option<String>,
    /// Duration text.
    pub d: Option<String>,
    /// Clock time text.
    pub t: Option<String>,
    /// Whether the call is running.
    pub run: bool,
    /// Body lines.
    pub lines: Vec<ToolLine>,
    /// Whether the call has output that can fold.
    pub foldable: bool,
    /// Link label and target shown on the right.
    pub link: Option<(&'static str, &'static str)>,
}

/// Drawing contract for one tools style.
pub trait ToolLook: Sync {
    /// Draws one tool call as transcript blocks.
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
}

/// Every tool calls style. A new one is a file in this folder and a row here.
pub static STYLES: Styles<ToolsStyle, dyn ToolLook> = Styles {
    name: "tool calls",
    all: &[
        StyleEntry {
            choice: ToolsStyle::Framed,
            name: "Framed",
            note: "A frame per step, in its colour",
            look: &framed::Framed,
        },
        StyleEntry {
            choice: ToolsStyle::Tree,
            name: "Tree",
            note: "Dot and branch. Least ink, easy to copy",
            look: &tree::Tree,
        },
        StyleEntry {
            choice: ToolsStyle::Cards,
            name: "Cards",
            note: "Filled blocks without lines",
            look: &cards::Cards,
        },
        StyleEntry {
            choice: ToolsStyle::Columns,
            name: "Columns",
            note: "Time, step and result in columns",
            look: &columns::Columns,
        },
        StyleEntry {
            choice: ToolsStyle::Badges,
            name: "Badges",
            note: "The step is a coloured badge",
            look: &badges::Badges,
        },
    ],
    get: |choices| choices.tools,
    set: |choices, choice| choices.tools = choice,
};

/// Builds a tool view and draws it with the chosen style.
pub fn blocks_for(state: &AppState, item: &TranscriptItem, width: u16, ctx: &DrawCtx) -> Vec<Block> {
    let Some(view) = view(item, state.view.pending_approval.is_some(), ctx) else {
        return Vec::new();
    };
    STYLES.look(&state.styles).draw(&view, width, ctx)
}

fn view(item: &TranscriptItem, asking: bool, ctx: &DrawCtx) -> Option<ToolView> {
    let TranscriptItem::Tool {
        name,
        arg,
        output,
        failed,
        started_ms,
        ended_ms,
        open,
        ..
    } = item
    else {
        return None;
    };
    let run = ended_ms.is_none() && !failed;
    let duration = ended_ms
        .map(|end| end.saturating_sub(*started_ms))
        .or_else(|| (run && !asking).then(|| ctx.tick_ms.saturating_sub(*started_ms)));
    let d = duration.filter(|ms| *ms > 0).map(fmt_duration);
    let t = Some(clock(*started_ms));
    if matches!(name.as_str(), "edit" | "write") {
        return Some(edit_view(
            name,
            arg,
            output.as_deref(),
            Look {
                run,
                failed: *failed,
                open: *open,
            },
            d,
            t,
        ));
    }
    let hue = if *failed { Hue::Err } else { tool_hue(name) };
    let mark = if run {
        Mark::Run
    } else if *failed {
        Mark::Fail
    } else {
        Mark::Ok
    };
    let mut lines = Vec::new();
    let mut result = None;
    if let Some(out) = output {
        let all: Vec<&str> = out.lines().collect();
        if name == "read" && !failed {
            result = Some(count(all.len(), "line"));
        } else if name == "todo" && !failed {
            // The step says it already, and the panel shows the list.
        } else {
            lines = output_lines(&all, *open);
        }
    }
    let waiting = if asking {
        "waiting for your answer"
    } else {
        "waiting for output…"
    };
    if run && lines.is_empty() {
        lines.push(ToolLine {
            segs: vec![(waiting.to_owned(), Tone::DimItalic)],
            bg: None,
            code: false,
        });
    }
    Some(ToolView {
        hue,
        mark,
        verb: verb(name).to_owned(),
        arg: arg.clone(),
        arg_hue: None,
        add: None,
        del: None,
        result,
        d,
        t,
        run,
        lines,
        foldable: output.is_some(),
        link: None,
    })
}

/// Lines of an output shown before it is opened.
const SHOWN: usize = 8;

/// The first lines of an output, or all of them once it is opened.
fn output_lines(all: &[&str], open: bool) -> Vec<ToolLine> {
    let shown = if open { usize::MAX } else { SHOWN };
    let mut lines: Vec<ToolLine> = all
        .iter()
        .take(shown)
        .map(|text| {
            let tone = match text.chars().next() {
                Some('✗') => Tone::Err,
                Some('✓') => Tone::Hue,
                _ => Tone::Soft,
            };
            ToolLine {
                segs: vec![((*text).to_owned(), tone)],
                bg: None,
                code: false,
            }
        })
        .collect();
    if all.len() > shown {
        lines.push(ToolLine {
            segs: vec![(format!("… {} more lines", all.len() - shown), Tone::DimUnderline)],
            bg: None,
            code: false,
        });
    }
    lines
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// How far an edit is, and whether its output is opened.
#[derive(Clone, Copy)]
struct Look {
    run: bool,
    failed: bool,
    open: bool,
}

fn edit_view(
    name: &str,
    arg: &str,
    output: Option<&str>,
    look: Look,
    d: Option<String>,
    t: Option<String>,
) -> ToolView {
    let rows: Vec<DiffLine> = diff_rows(output.unwrap_or_default())
        .into_iter()
        .filter_map(|row| match row {
            DiffRow::Line(line) => Some(line),
            DiffRow::Hunk(_) => None,
        })
        .collect();
    let changed = |sign| rows.iter().filter(|row| row.sign == sign).count() as u32;
    let (add, del) = (changed('+'), changed('-'));
    let is_diff = add + del > 0 && !look.failed;
    let lines = if is_diff {
        rows.iter().map(diff_line).collect()
    } else {
        output_lines(
            &output.map(|text| text.lines().collect::<Vec<_>>()).unwrap_or_default(),
            look.open,
        )
    };
    ToolView {
        hue: if look.failed { Hue::Err } else { Hue::Acc },
        mark: match look {
            Look { run: true, .. } => Mark::Run,
            Look { failed: true, .. } => Mark::Fail,
            Look { .. } => Mark::Ok,
        },
        verb: name.to_owned(),
        arg: arg.to_owned(),
        arg_hue: Some(Hue::Cyan),
        add: is_diff.then_some(add),
        del: is_diff.then_some(del),
        result: None,
        d,
        t,
        run: look.run,
        lines,
        foldable: output.is_some(),
        link: is_diff.then_some(("full diff", "diff")),
    }
}

fn diff_line(row: &DiffLine) -> ToolLine {
    let (tone, bg) = match row.sign {
        '+' => (Tone::Add, Some(Surface::Tint(Hue::Add))),
        '-' => (Tone::Del, Some(Surface::Tint(Hue::Del))),
        _ => (Tone::Soft, None),
    };
    let sign = if row.sign == '-' { '−' } else { row.sign };
    let number = row.new.or(row.old).map_or_else(String::new, |n| n.to_string());
    ToolLine {
        segs: vec![
            (format!("{number:>3}"), if bg.is_some() { tone } else { Tone::Line }),
            (format!("  {sign} "), tone),
            (row.text.clone(), tone),
        ],
        bg,
        // What is gone stays in one colour.
        code: row.sign != '-',
    }
}

/// The word people know a tool by.
fn verb(name: &str) -> &str {
    if name == "shell" { "run" } else { name }
}

fn tool_hue(name: &str) -> Hue {
    match name {
        "read" | "search" | "list" | "explore" => Hue::Cyan,
        "todo" => Hue::Vio,
        "edit" | "write" => Hue::Acc,
        "run" | "test" | "shell" => Hue::Ok,
        "mcp" => Hue::Rose,
        _ => Hue::Acc,
    }
}

fn clock(ms: u64) -> String {
    let total = ms / 1000;
    format!("00:{:02}:{:02}", total / 60, total % 60)
}
