//! Styled transcript item rendering matching `brand/tui/src/transcript.js`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::kit::{put_segs, wrap_text};
use crate::screens::header::spin_glyph;
use crate::store::{AppState, TranscriptItem};
use crate::theme::Palette;

type StyledLine = Vec<(String, Style)>;

/// Renders transcript items bottom-up inside `area`, returning `(total_lines, view_rows, start_offset)`.
pub fn draw_transcript(buf: &mut Buffer, area: Rect, state: &AppState, pal: Palette) -> (usize, usize, usize) {
    let w = usize::from(area.width).max(1);
    let spin = spin_glyph(state);
    let mut lines: Vec<StyledLine> = Vec::new();
    for item in &state.transcript {
        if !lines.is_empty() {
            lines.push(Vec::new());
        }
        render_item(&mut lines, item, w, state.timestamps, &spin, pal);
    }
    if let Some(ask) = &state.pending_approval {
        if !lines.is_empty() {
            lines.push(Vec::new());
        }
        render_approval_box(&mut lines, &ask.summary, ask.untrusted, w, pal);
    }
    let total = lines.len();
    let view = usize::from(area.height);
    let max_off = total.saturating_sub(view);
    let off = state.scroll.min(max_off);
    let start = max_off.saturating_sub(off);
    for (row, segs) in lines.iter().skip(start).take(view).enumerate() {
        let refs: Vec<(&str, Style)> = segs.iter().map(|(s, st)| (s.as_str(), *st)).collect();
        put_segs(buf, area.x, area.y + row as u16, area.width, &refs);
    }
    (total, view, start)
}

fn render_item(
    lines: &mut Vec<StyledLine>,
    item: &TranscriptItem,
    w: usize,
    timestamps: bool,
    spin: &str,
    pal: Palette,
) {
    match item {
        TranscriptItem::User { at, text } => {
            let right = if timestamps { at.as_str() } else { "" };
            lines.push(lr_line(&[("you".to_owned(), pal.ink_bold())], right, pal.dim(), w));
            for l in wrap_text(text, w) {
                lines.push(vec![(l, pal.ink())]);
            }
        }
        TranscriptItem::Thinking { at, text } => {
            let right = if timestamps { at.as_str() } else { "" };
            lines.push(lr_line(&[("▾ thought".to_owned(), pal.dim())], right, pal.dim(), w));
            for l in wrap_text(text, w.saturating_sub(4)) {
                lines.push(vec![("  │ ".to_owned(), pal.line()), (l, pal.dim())]);
            }
        }
        TranscriptItem::Reply { at, text } => {
            let right = if timestamps { at.as_str() } else { "" };
            lines.push(lr_line(
                &[("● ".to_owned(), pal.acc()), ("solo".to_owned(), pal.ink_bold())],
                right,
                pal.dim(),
                w,
            ));
            for l in wrap_text(text, w) {
                lines.push(vec![(l, pal.ink())]);
            }
        }
        TranscriptItem::Tool {
            name,
            arg,
            output,
            failed,
            ..
        } => {
            render_tool(
                lines,
                ToolView {
                    name,
                    arg,
                    output: output.as_deref(),
                    failed: *failed,
                    spin,
                    width: w,
                },
                pal,
            );
        }
        TranscriptItem::Notice { text } => {
            let prefix = "── ";
            let mid = format!("{text} ");
            let used = prefix.chars().count() + mid.chars().count() + 1;
            let tail = "─".repeat(w.saturating_sub(used).max(2));
            lines.push(vec![
                (prefix.to_owned(), pal.line()),
                (mid, pal.dim()),
                (tail, pal.line()),
            ]);
        }
        TranscriptItem::Error { message, retryable } => {
            lines.push(vec![("✗ ".to_owned(), pal.err()), (message.clone(), pal.ink_bold())]);
            if *retryable {
                lines.push(vec![(
                    "  retryable error; try again or switch model".to_owned(),
                    pal.dim(),
                )]);
            }
        }
    }
}

struct ToolView<'a> {
    name: &'a str,
    arg: &'a str,
    output: Option<&'a str>,
    failed: bool,
    spin: &'a str,
    width: usize,
}

fn render_tool(lines: &mut Vec<StyledLine>, tool: ToolView<'_>, pal: Palette) {
    let ToolView {
        name,
        arg,
        output,
        failed,
        spin,
        width: w,
    } = tool;
    let fold = if output.is_some() { "▾ " } else { "  " };
    let (mark, mstyle) = if output.is_none() {
        (spin, pal.acc())
    } else if failed {
        ("✗", pal.err())
    } else {
        ("✓", pal.ok())
    };
    lines.push(vec![
        (fold.to_owned(), pal.dim()),
        (mark.to_owned(), mstyle),
        (format!(" {name:<7}"), pal.ink()),
        (arg.to_owned(), if failed { pal.ink() } else { pal.dim() }),
    ]);
    let Some(out) = output else {
        return;
    };
    for line in out.lines().take(6) {
        let style = diff_line_style(line, failed, pal);
        let clipped: String = line.chars().take(w.saturating_sub(6)).collect();
        lines.push(vec![("    │ ".to_owned(), pal.line()), (clipped, style)]);
    }
}

fn diff_line_style(line: &str, failed: bool, pal: Palette) -> Style {
    if failed || line.starts_with('✗') {
        pal.err()
    } else if line.starts_with('+') && !line.starts_with("+++") {
        pal.ok()
    } else if (line.starts_with('-') || line.starts_with('−')) && !line.starts_with("---") {
        pal.err()
    } else {
        pal.dim()
    }
}

fn render_approval_box(lines: &mut Vec<StyledLine>, summary: &str, untrusted: bool, w: usize, pal: Palette) {
    let bw = w.clamp(28, 72);
    let inner_w = bw.saturating_sub(4);
    let fill = "─".repeat(bw.saturating_sub(14));
    lines.push(vec![
        ("╭─ ".to_owned(), pal.acc()),
        ("needs you".to_owned(), pal.acc_bold()),
        (format!(" {fill}╮"), pal.acc()),
    ]);
    lines.push(box_row(
        &[
            ("solo".to_owned(), pal.ink_bold()),
            (" wants to run an action".to_owned(), pal.ink()),
        ],
        inner_w,
        pal,
    ));
    let cmd_text: String = format!("  {summary}").chars().take(inner_w).collect();
    lines.push(box_row(&[(cmd_text, pal.ink_bold())], inner_w, pal));
    lines.push(box_row(&[], inner_w, pal));
    let mut btns = vec![(" y allow once ".to_owned(), pal.acc_rev())];
    if !untrusted {
        btns.push(("  ".to_owned(), pal.ink()));
        btns.push(("[".to_owned(), pal.line()));
        btns.push(("a".to_owned(), pal.ink_bold()));
        btns.push((" always".to_owned(), pal.ink()));
        btns.push(("]".to_owned(), pal.line()));
    }
    btns.push(("  ".to_owned(), pal.ink()));
    btns.push(("[".to_owned(), pal.line()));
    btns.push(("n".to_owned(), pal.ink_bold()));
    btns.push((" no".to_owned(), pal.ink()));
    btns.push(("]".to_owned(), pal.line()));
    lines.push(box_row(&btns, inner_w, pal));
    lines.push(vec![(format!("╰{}╯", "─".repeat(bw.saturating_sub(2))), pal.acc())]);
}

fn box_row(segs: &[(String, Style)], inner_w: usize, pal: Palette) -> StyledLine {
    let used: usize = segs.iter().map(|(s, _)| s.chars().count()).sum();
    let pad = " ".repeat(inner_w.saturating_sub(used));
    let mut row = Vec::with_capacity(segs.len() + 3);
    row.push(("│ ".to_owned(), pal.acc()));
    row.extend(segs.iter().cloned());
    row.push((pad, pal.ink()));
    row.push((" │".to_owned(), pal.acc()));
    row
}

fn lr_line(left: &[(String, Style)], right: &str, right_style: Style, w: usize) -> StyledLine {
    let left_len: usize = left.iter().map(|(s, _)| s.chars().count()).sum();
    let right_len = right.chars().count();
    let mut out = left.to_vec();
    if right_len > 0 && left_len + 1 + right_len <= w {
        out.push((" ".repeat(w - left_len - right_len), right_style));
        out.push((right.to_owned(), right_style));
    }
    out
}
