//! Tool call styles: one plain view struct built from transcript items, one trait per style.

pub mod badges;
pub mod paint;
pub mod cards;
pub mod columns;
pub mod framed;
pub mod tree;

pub(crate) use paint::{counts, frame_rows, link_segs, mark_char, result_segs, styled, surface_color, tone_style};



use crate::kit::Block;
use crate::store::{AppState, TranscriptItem};
use crate::styles::{DrawCtx, tools_style};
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
pub trait ToolStyle: Sync {
    /// Draws one tool call as transcript blocks.
    fn draw(&self, view: &ToolView, width: u16, ctx: &DrawCtx) -> Vec<Block>;
}

/// Builds a tool view and draws it with the chosen style.
pub fn blocks_for(state: &AppState, item: &TranscriptItem, width: u16, ctx: &DrawCtx) -> Vec<Block> {
    let Some(view) = view(item, ctx) else {
        return Vec::new();
    };
    tools_style(state.styles.tools).draw(&view, width, ctx)
}

fn view(item: &TranscriptItem, ctx: &DrawCtx) -> Option<ToolView> {
    let TranscriptItem::Tool {
        name,
        arg,
        output,
        failed,
        started_ms,
        ended_ms,
        ..
    } = item
    else {
        return None;
    };
    let run = ended_ms.is_none() && !failed;
    let duration = ended_ms
        .map(|end| end.saturating_sub(*started_ms))
        .or_else(|| run.then(|| ctx.tick_ms.saturating_sub(*started_ms)));
    let d = duration.map(fmt_duration);
    let t = Some(clock(*started_ms));
    if matches!(name.as_str(), "edit" | "write") {
        return Some(edit_view(name, arg, output.as_deref(), run, d, t));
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
    if let Some(out) = output {
        let all: Vec<&str> = out.lines().collect();
        for text in all.iter().take(8) {
            let tone = if text.starts_with('✗') {
                Tone::Err
            } else if text.starts_with('✓') {
                Tone::Hue
            } else {
                Tone::Soft
            };
            lines.push(ToolLine {
                segs: vec![((*text).to_owned(), tone)],
                bg: None,
            });
        }
        if all.len() > 8 {
            lines.push(ToolLine {
                segs: vec![
                    (format!("… {} more lines", all.len() - 8), Tone::DimUnderline),
                    ("  ^o".to_owned(), Tone::Key),
                ],
                bg: None,
            });
        }
    }
    if run && lines.is_empty() {
        lines.push(ToolLine {
            segs: vec![("waiting for output…".to_owned(), Tone::DimItalic)],
            bg: None,
        });
    }
    Some(ToolView {
        hue,
        mark,
        verb: name.clone(),
        arg: arg.clone(),
        arg_hue: None,
        add: None,
        del: None,
        result: None,
        d,
        t,
        run,
        lines,
        foldable: output.is_some(),
        link: None,
    })
}

fn edit_view(
    name: &str,
    arg: &str,
    output: Option<&str>,
    run: bool,
    d: Option<String>,
    t: Option<String>,
) -> ToolView {
    let raw: Vec<&str> = output.map(|s| s.lines().collect()).unwrap_or_default();
    let adds = raw.iter().filter(|l| split_diff(l).0 == '+').count() as u32;
    let dels = raw.iter().filter(|l| split_diff(l).0 == '-').count() as u32;
    let lines = raw
        .iter()
        .enumerate()
        .map(|(idx, line)| {
            let (sign, text) = split_diff(line);
            let sign_char = if sign == '-' { '−' } else { sign };
            let (tone, bg) = match sign {
                '+' => (Tone::Add, Some(Surface::Tint(Hue::Add))),
                '-' => (Tone::Del, Some(Surface::Tint(Hue::Del))),
                _ => (Tone::Soft, None),
            };
            let number_tone = if sign == ' ' { Tone::Line } else { tone };
            ToolLine {
                segs: vec![
                    (format!("{:>3}", idx + 1), number_tone),
                    (format!("  {sign_char} "), tone),
                    (text.to_owned(), tone),
                ],
                bg,
            }
        })
        .collect();
    ToolView {
        hue: Hue::Acc,
        mark: if run {
            Mark::Run
        } else {
            Mark::Ok
        },
        verb: name.to_owned(),
        arg: arg.to_owned(),
        arg_hue: Some(Hue::Cyan),
        add: Some(adds),
        del: Some(dels),
        result: None,
        d,
        t,
        run,
        lines,
        foldable: output.is_some(),
        link: Some(("full diff", "diff")),
    }
}

fn split_diff(line: &str) -> (char, &str) {
    if let Some(rest) = line.strip_prefix('+')
        && !line.starts_with("+++")
    {
        return ('+', rest);
    }
    if let Some(rest) = line.strip_prefix('-')
        && !line.starts_with("---")
    {
        return ('-', rest);
    }
    if let Some(rest) = line.strip_prefix('−') {
        return ('-', rest);
    }
    (' ', line)
}

fn tool_hue(name: &str) -> Hue {
    match name {
        "read" | "search" | "list" | "explore" => Hue::Cyan,
        "edit" | "write" => Hue::Acc,
        "run" | "test" | "shell" => Hue::Ok,
        "mcp" => Hue::Rose,
        _ => Hue::Acc,
    }
}

fn fmt_duration(ms: u64) -> String {
    if ms < 10_000 {
        format!("{:.1}s", ms as f64 / 1000.0)
    } else {
        format!("{}s", (ms as f64 / 1000.0).round() as u64)
    }
}

fn clock(ms: u64) -> String {
    let total = ms / 1000;
    format!("00:{:02}:{:02}", total / 60, total % 60)
}
