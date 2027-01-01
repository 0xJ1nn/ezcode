//! Collapsed and expanded summary row for a contiguous group of tool calls.

use ez_protocol::Look;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;

use crate::kit::{
    Block, DiffRow, Line, RuleLine, Segs, clip, diff_rows, fmt_duration, lr, plain, put_segs, put_str, seg_len,
    spin_glyph,
};
use crate::store::TranscriptItem;
use crate::styles::DrawCtx;
use crate::theme::{Hue, Palette};

/// Draws a horizontal divider rule line inside `area`.
pub(super) fn draw_rule(buf: &mut Buffer, area: Rect, y: u16, rule: &RuleLine, pal: Palette) {
    let segs_len = |s: &[(String, _)]| s.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
    let reserved = if rule.left.is_empty() {
        0
    } else {
        segs_len(&rule.left) + 4
    } + if rule.right.is_empty() {
        0
    } else {
        segs_len(&rule.right) + 4
    };
    let n = usize::from(area.width).saturating_sub(reserved);
    let (mut cx, rule_style) = (area.x, pal.rule());
    if !rule.left.is_empty() {
        cx = put_str(buf, cx, y, area.width, "── ", rule_style);
        cx = put_segs(buf, cx, y, area.width, &rule.left);
        cx = put_str(buf, cx, y, area.width, " ", rule_style);
    }
    cx = put_str(buf, cx, y, area.width, &"─".repeat(n), rule_style);
    if !rule.right.is_empty() {
        cx = put_str(buf, cx, y, area.width, " ", rule_style);
        cx = put_segs(buf, cx, y, area.width, &rule.right);
        let _ = put_str(buf, cx, y, area.width, " ──", rule_style);
    }
}

/// Draws a single plain or tinted line inside `area`.
pub(super) fn draw_plain_line(buf: &mut Buffer, area: Rect, y: u16, line: &Line, pal: Palette) {
    let pad = line.pad.min(area.width / 2);
    if let Some(surface) = line.bg.filter(|_| pal.look != Look::Term16) {
        let from = line.from.min(area.width);
        surface.paint(buf, Rect::new(area.x + from, y, area.width.saturating_sub(from), 1));
    }
    put_segs(buf, area.x + pad, y, area.width.saturating_sub(pad * 2), &line.segs);
}

/// Renders one compact summary line for `tools` (`▸ 6 tool calls  3 read · 2 search · 1 edit  2.4s`).
pub(super) fn summary_row(
    tools: &[&TranscriptItem],
    expanded: bool,
    asking: bool,
    width: usize,
    ctx: &DrawCtx,
) -> Vec<Block> {
    if tools.is_empty() {
        return Vec::new();
    }
    let pal = ctx.pal;
    let stats = GroupStats::collect(tools, asking, ctx.tick_ms);
    let (mark, mark_style) = if stats.running {
        (format!("{} ", spin_glyph(ctx.motion, ctx.tick_ms)), pal.ok())
    } else if stats.failed > 0 {
        ("✗ ".to_owned(), pal.err())
    } else {
        (if expanded { "▾ " } else { "▸ " }.to_owned(), pal.cyan())
    };
    let count_word = if tools.len() == 1 {
        "1 tool call".to_owned()
    } else {
        format!("{} tool calls", tools.len())
    };
    let count_style = if stats.failed > 0 {
        pal.err().add_modifier(Modifier::BOLD)
    } else {
        pal.ink_bold()
    };
    let mut left: Segs = vec![(mark, mark_style), (count_word, count_style)];

    let mut right: Segs = Vec::new();
    if let Some(hint) = (!expanded && !stats.running).then_some("^o expand") {
        right.push((hint.to_owned(), pal.line()));
        if stats.duration.is_some() {
            right.push(("  ".to_owned(), pal.text()));
        }
    }
    if let Some(d) = &stats.duration {
        right.push((d.clone(), pal.line()));
    }

    let detail_room = width.saturating_sub(seg_len(&left) + seg_len(&right) + 4);
    if detail_room >= 8 {
        let detail = detail_text(&stats, tools.len(), detail_room);
        if !detail.is_empty() {
            left.push(("  ".to_owned(), pal.text()));
            let style = if stats.failed > 0 && !stats.running {
                pal.err()
            } else {
                pal.dim()
            };
            left.push((detail, style));
        }
    }
    if (stats.added > 0 || stats.removed > 0) && seg_len(&left) + seg_len(&right) + 12 < width {
        left.push(("  ".to_owned(), pal.text()));
        if stats.added > 0 {
            left.push((format!("+{}", stats.added), pal.fg(pal.hue_color(Hue::Add))));
        }
        if stats.added > 0 && stats.removed > 0 {
            left.push((" ".to_owned(), pal.text()));
        }
        if stats.removed > 0 {
            left.push((format!("−{}", stats.removed), pal.fg(pal.hue_color(Hue::Del))));
        }
    }
    vec![plain(lr(left, right, width, pal))]
}

struct GroupStats {
    running: bool,
    asking: bool,
    failed: usize,
    active_label: Option<String>,
    failed_label: Option<String>,
    single_label: Option<String>,
    counts: Vec<(&'static str, usize)>,
    added: u32,
    removed: u32,
    duration: Option<String>,
}

impl GroupStats {
    fn collect(tools: &[&TranscriptItem], asking: bool, tick_ms: u64) -> Self {
        let mut running = false;
        let mut failed = 0usize;
        let mut active_label = None;
        let mut failed_label = None;
        let mut single_label = None;
        let mut counts: Vec<(&'static str, usize)> = Vec::new();
        let mut added = 0u32;
        let mut removed = 0u32;
        let mut min_start = u64::MAX;
        let mut max_end = 0u64;
        let mut has_time = false;

        for item in tools {
            let TranscriptItem::Tool {
                name,
                arg,
                output,
                failed: call_failed,
                started_ms,
                ended_ms,
                ..
            } = item
            else {
                continue;
            };
            let label = verb(name);
            if let Some((_, count)) = counts.iter_mut().find(|(seen, _)| *seen == label) {
                *count += 1;
            } else {
                counts.push((label, 1));
            }
            let call_running = ended_ms.is_none() && !call_failed;
            if call_running {
                running = true;
                active_label = Some(short_call(label, arg));
            }
            if *call_failed {
                failed += 1;
                let msg = output
                    .as_deref()
                    .and_then(|out| out.lines().find(|line| !line.trim().is_empty()))
                    .map(str::trim);
                failed_label = Some(match msg {
                    Some(reason) => format!("{}: {reason}", short_call(label, arg)),
                    None => short_call(label, arg),
                });
            }
            if tools.len() == 1 {
                single_label = Some(short_call(label, arg));
            }
            if matches!(name.as_str(), "edit" | "write")
                && !call_failed
                && let Some(out) = output
            {
                for row in diff_rows(out) {
                    if let DiffRow::Line(line) = row {
                        if line.sign == '+' {
                            added += 1;
                        } else if line.sign == '-' {
                            removed += 1;
                        }
                    }
                }
            }
            min_start = min_start.min(*started_ms);
            if let Some(end) = ended_ms {
                max_end = max_end.max(*end);
                has_time = true;
            } else if call_running && !asking {
                max_end = max_end.max(tick_ms);
                has_time = true;
            }
        }

        let duration = (has_time && max_end > min_start).then(|| fmt_duration(max_end - min_start));
        Self {
            running,
            asking,
            failed,
            active_label,
            failed_label,
            single_label,
            counts,
            added,
            removed,
            duration,
        }
    }
}

fn detail_text(stats: &GroupStats, total: usize, room: usize) -> String {
    let raw = if stats.running {
        if stats.asking {
            "waiting for your answer".to_owned()
        } else if let Some(active) = &stats.active_label {
            format!("running {active}")
        } else {
            "running…".to_owned()
        }
    } else if stats.failed > 0 {
        let mut parts = vec![format!("{} failed", stats.failed)];
        if let Some(bad) = &stats.failed_label {
            parts.push(bad.clone());
        }
        parts.join(" · ")
    } else if total == 1
        && let Some(only) = &stats.single_label
    {
        only.clone()
    } else {
        stats
            .counts
            .iter()
            .map(|(name, n)| format!("{n} {name}"))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    clip(&raw, room)
}

fn short_call(verb: &str, arg: &str) -> String {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        verb.to_owned()
    } else {
        format!("{verb} {trimmed}")
    }
}

fn verb(name: &str) -> &'static str {
    match name {
        "shell" | "run" => "run",
        "read" => "read",
        "edit" => "edit",
        "write" => "write",
        "search" => "search",
        "git" => "git",
        "web" => "web",
        "jobs" => "jobs",
        "todo" => "todo",
        "skill" => "skill",
        _ => "tool",
    }
}
