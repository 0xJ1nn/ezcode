//! Shared helpers for element style snapshot tests.

use ez_protocol::{Look, Motion};
use ez_tui::kit::{Block, FrameCtx, FrameSpec, RuleLine, draw_frame, fill, put_segs, put_str};
use ez_tui::styles::bar::Dial;
use ez_tui::styles::tabs::{Doing, Tab};
use ez_tui::styles::tokens::TokenView;
use ez_tui::styles::tools::{Mark, Surface, Tone, ToolLine, ToolView};
use ez_tui::theme::{Hue, Palette};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub fn buffer_text(buf: &Buffer) -> String {
    let mut lines = Vec::with_capacity(usize::from(buf.area.height));
    for y in 0..buf.area.height {
        let mut line = String::with_capacity(usize::from(buf.area.width));
        for x in 0..buf.area.width {
            line.push_str(buf.cell((x, y)).map_or(" ", |c| c.symbol()));
        }
        lines.push(line);
    }
    lines.join("\n")
}

pub fn snapshot(name: &str, width: u16, height: u16, draw: impl FnOnce(&mut Buffer)) {
    let dir = format!("{}/tests/snapshots/element_styles", env!("CARGO_MANIFEST_DIR"));
    let _ = std::fs::create_dir_all(&dir);
    let pal = Palette::for_look(Look::Void);
    let mut buf = TestBackend::new(width, height).buffer().clone();
    fill(&mut buf, Rect::new(0, 0, width, height), pal.ink());
    draw(&mut buf);
    let text = buffer_text(&buf);
    let path = format!("{dir}/{name}.txt");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !std::path::Path::new(&path).exists() {
        let _ = std::fs::write(&path, format!("{text}\n"));
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text, expected.trim_end_matches('\n'), "{name}");
}

/// The config name of a style, as snapshot files are named.
pub fn style_id(choice: impl std::fmt::Debug) -> String {
    format!("{choice:?}").to_lowercase()
}

pub fn render_blocks(buf: &mut Buffer, area: Rect, blocks: &[Block], pal: Palette) {
    let mut y = area.y;
    for block in blocks {
        let height = block.height() as u16;
        if y + height > area.bottom() {
            break;
        }
        match block {
            Block::Line(line) => {
                if let Some(bg) = line.bg {
                    let from = line.from.min(area.width);
                    bg.paint(buf, Rect::new(area.x + from, y, area.width.saturating_sub(from), 1));
                }
                let pad = line.pad.min(area.width / 2);
                let width = area.width.saturating_sub(pad * 2);
                put_segs(buf, area.x + pad, y, width, &line.segs);
            }
            Block::Rule(rule) => draw_rule(buf, area, y, rule, pal),
            Block::Frame(frame) | Block::Card(frame) => {
                let spec = FrameSpec {
                    edge: frame.edge,
                    fill: frame.fill,
                    title: &frame.title,
                    right: &frame.right,
                    rows: &frame.rows,
                    sweep: frame.sweep,
                };
                let mut ctx = FrameCtx {
                    buf,
                    pal,
                    tick_ms: 1200,
                    motion: Motion::Full,
                    clip: area,
                };
                if matches!(block, Block::Card(_)) {
                    ez_tui::kit::draw_card(&mut ctx, area.x, y as i32, area.width, &spec);
                } else {
                    draw_frame(&mut ctx, area.x, y as i32, area.width, &spec);
                }
            }
        }
        y += height;
    }
}

fn draw_rule(buf: &mut Buffer, area: Rect, y: u16, rule: &RuleLine, pal: Palette) {
    let left_len = rule.left.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
    let right_len = rule.right.iter().map(|(t, _)| t.chars().count()).sum::<usize>();
    let reserved =
        if rule.left.is_empty() { 0 } else { left_len + 4 } + if rule.right.is_empty() { 0 } else { right_len + 4 };
    let n = usize::from(area.width).saturating_sub(reserved);
    let mut cx = area.x;
    if !rule.left.is_empty() {
        cx = put_str(buf, cx, y, area.width, "── ", pal.rule());
        cx = put_segs(buf, cx, y, area.width, &rule.left);
        cx = put_str(buf, cx, y, area.width, " ", pal.rule());
    }
    cx = put_str(buf, cx, y, area.width, &"─".repeat(n), pal.rule());
    if !rule.right.is_empty() {
        cx = put_str(buf, cx, y, area.width, " ", pal.rule());
        cx = put_segs(buf, cx, y, area.width, &rule.right);
        let _ = put_str(buf, cx, y, area.width, " ──", pal.rule());
    }
}

pub fn sample_tab(cur: bool, n: usize, mark: char, hue: Hue) -> Tab {
    let text = if cur { "billing webhooks" } else { "docs for webhooks" };
    Tab {
        doing: Doing::Waits,
        index: n - 1,
        id: format!("s-{n}"),
        text: text.to_owned(),
        len: text.chars().count() as u16,
        cur,
        n,
        mark,
        mark_hue: hue,
        x: 0,
        y: 0,
    }
}

pub fn sample_dials() -> Vec<Dial> {
    vec![
        Dial {
            id: "mode",
            label: "Build".to_owned(),
            hue: Some(Hue::Acc),
        },
        Dial {
            id: "model",
            label: "glm-4.6".to_owned(),
            hue: None,
        },
        Dial {
            id: "effort",
            label: "medium".to_owned(),
            hue: None,
        },
        Dial {
            id: "provider",
            label: "Zhipu AI".to_owned(),
            hue: None,
        },
    ]
}

pub fn sample_token_view() -> TokenView {
    TokenView {
        acts: true,
        word: "thinking".to_owned(),
        hue: Hue::Vio,
        mode: Some(("Build".to_owned(), Hue::Acc)),
        model: Some("glm-4.6".to_owned()),
        d: Some("4.2s".to_owned()),
        tok: Some("1.9k".to_owned()),
        tps: Some("64".to_owned()),
        cache: Some("61%".to_owned()),
        cost: Some("$0.01".to_owned()),
        split: [320, 1200, 380],
        p: 0.5,
        failed: false,
    }
}

pub fn sample_tool_view() -> ToolView {
    ToolView {
        hue: Hue::Acc,
        mark: Mark::Ok,
        verb: "edit".to_owned(),
        arg: "billing/webhooks.ts".to_owned(),
        arg_hue: Some(Hue::Cyan),
        add: Some(2),
        del: Some(1),
        result: None,
        d: Some("0.2s".to_owned()),
        t: Some("14:02:24".to_owned()),
        run: false,
        lines: vec![
            ToolLine {
                code: true,
                segs: vec![
                    (" 39".to_owned(), Tone::Del),
                    ("  − ".to_owned(), Tone::Del),
                    ("  if (!evt) return".to_owned(), Tone::Del),
                ],
                bg: Some(Surface::Tint(Hue::Del)),
            },
            ToolLine {
                code: true,
                segs: vec![
                    (" 39".to_owned(), Tone::Add),
                    ("  + ".to_owned(), Tone::Add),
                    ("  if (await seen(evt.id)) return ok()".to_owned(), Tone::Add),
                ],
                bg: Some(Surface::Tint(Hue::Add)),
            },
            ToolLine {
                code: true,
                segs: vec![
                    (" 40".to_owned(), Tone::Line),
                    ("    ".to_owned(), Tone::Soft),
                    ("  await remember(evt.id)".to_owned(), Tone::Soft),
                ],
                bg: None,
            },
        ],
        foldable: true,
        link: Some(("full diff", "diff")),
    }
}
