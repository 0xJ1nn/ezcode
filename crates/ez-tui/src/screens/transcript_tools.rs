//! Tool and edit/diff transcript frames matching `T.render`.

use ratatui::style::Modifier;

use super::transcript_view::{Block, FrameBlock, RenderCtx, plain};
use crate::kit::FrameRow;
use crate::theme::{Hue, Palette};

fn tool_hue(name: &str, failed: bool) -> Hue {
    if failed {
        return Hue::Err;
    }
    match name {
        "read" | "search" | "list" | "explore" => Hue::Cyan,
        "edit" | "write" => Hue::Acc,
        "run" | "test" | "shell" => Hue::Ok,
        "mcp" => Hue::Rose,
        _ => Hue::Acc,
    }
}

pub(super) fn render_tool(
    blocks: &mut Vec<Block>,
    name: &str,
    arg: &str,
    output: Option<&str>,
    failed: bool,
    ctx: &RenderCtx,
    pal: Palette,
) {
    if matches!(name, "edit" | "write") {
        render_edit(blocks, name, arg, output, failed, ctx, pal);
        return;
    }
    let hue = tool_hue(name, failed);
    let hue_color = pal.hue_color(hue);
    let run = output.is_none() && !failed;
    let (mark, mark_style) = if run {
        (ctx.spin, pal.fg(hue_color))
    } else if failed {
        ("✗", pal.err())
    } else {
        ("✓", pal.fg(hue_color))
    };
    let head = vec![
        (mark.to_owned(), mark_style),
        (format!(" {name}"), pal.ink_bold()),
        (format!("  {arg}"), pal.text()),
    ];
    if !run && output.is_none() {
        let mut line = vec![("  ".to_owned(), pal.fg(hue_color))];
        line.extend(head);
        blocks.push(plain(line));
        return;
    }
    let right = if run {
        vec![("running".to_owned(), pal.line())]
    } else {
        Vec::new()
    };
    let mut rows = Vec::new();
    if let Some(out) = output {
        let lines: Vec<&str> = out.lines().collect();
        let cap = 8;
        for text in lines.iter().take(cap) {
            let style = if text.starts_with('✗') {
                pal.err()
            } else if text.starts_with('✓') {
                pal.fg(hue_color)
            } else {
                pal.soft()
            };
            rows.push(FrameRow {
                segs: vec![((*text).to_owned(), style)],
                bg: None,
            });
        }
        if lines.len() > cap {
            rows.push(FrameRow {
                segs: vec![
                    (format!("… {} more lines  ", lines.len() - cap), pal.line()),
                    ("^o".to_owned(), pal.key()),
                    (" to expand".to_owned(), pal.line()),
                ],
                bg: None,
            });
        }
    }
    if run && rows.is_empty() {
        rows.push(FrameRow {
            segs: vec![(
                "waiting for output…".to_owned(),
                pal.dim().add_modifier(Modifier::ITALIC),
            )],
            bg: None,
        });
    }
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.edge(hue),
        fill: Some(pal.faint(hue)),
        title: head,
        right,
        rows,
        sweep: run.then_some(hue_color),
    }));
}

fn split_diff_line(line: &str) -> (char, &str) {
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

fn render_edit(
    blocks: &mut Vec<Block>,
    name: &str,
    arg: &str,
    output: Option<&str>,
    failed: bool,
    ctx: &RenderCtx,
    pal: Palette,
) {
    let run = output.is_none() && !failed;
    let (mark, mark_style) = if run {
        (ctx.spin, pal.acc())
    } else if failed {
        ("✗", pal.err())
    } else {
        ("✓", pal.acc())
    };
    let lines: Vec<&str> = output.map(|s| s.lines().collect()).unwrap_or_default();
    let adds = lines.iter().filter(|l| split_diff_line(l).0 == '+').count();
    let dels = lines.iter().filter(|l| split_diff_line(l).0 == '-').count();
    let mut title = vec![
        (mark.to_owned(), mark_style),
        (format!(" {name}"), pal.ink_bold()),
        (format!("  {arg}  "), pal.cyan()),
        (format!("+{adds}"), pal.add().add_modifier(Modifier::BOLD)),
    ];
    if dels > 0 {
        title.push((format!(" −{dels}"), pal.del().add_modifier(Modifier::BOLD)));
    }
    let right = vec![("full diff".to_owned(), pal.acc().add_modifier(Modifier::UNDERLINED))];
    let mut rows = Vec::new();
    for (idx, raw) in lines.iter().enumerate() {
        let (sign, text) = split_diff_line(raw);
        let (fg, bg) = match sign {
            '+' => (pal.add(), Some(pal.tint(Hue::Add))),
            '-' => (pal.del(), Some(pal.tint(Hue::Del))),
            _ => (pal.soft(), None),
        };
        let sign_char = if sign == '-' { '−' } else { sign };
        let number_style = if sign == ' ' { pal.line() } else { fg };
        rows.push(FrameRow {
            segs: vec![
                (format!("{:>3}", idx + 1), number_style),
                (format!("  {sign_char} "), fg),
                (text.to_owned(), fg),
            ],
            bg,
        });
    }
    if run && rows.is_empty() {
        rows.push(FrameRow {
            segs: vec![(
                "waiting for output…".to_owned(),
                pal.dim().add_modifier(Modifier::ITALIC),
            )],
            bg: None,
        });
    }
    blocks.push(Block::Frame(FrameBlock {
        edge: pal.edge(Hue::Acc),
        fill: Some(pal.faint(Hue::Acc)),
        title,
        right,
        rows,
        sweep: run.then_some(pal.hue_color(Hue::Acc)),
    }));
}
