//! Style assertions for framed items, diff tints, user cards and session bars.

use ez_core::question;
use ez_protocol::{Look, MemberState, ModelId, PendingApproval, ToolsStyle, TranscriptMode};
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen, TranscriptItem};
use ez_tui::theme::{Hue, Palette};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

fn state_with(items: Vec<TranscriptItem>, look: Look) -> AppState {
    let mut state = AppState::new(
        Screen::Session,
        "~/checkout",
        ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
    );
    state.look = look;
    state.view.member_state = MemberState::Tool;
    state.tick_ms = 0;
    state.view.transcript = items;
    state
}

fn render_buf(state: &mut AppState, width: u16, height: u16) -> Buffer {
    let mut buf = TestBackend::new(width, height).buffer().clone();
    render(&mut buf, Rect::new(0, 0, width, height), state);
    buf
}

fn row_text(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width)
        .filter_map(|x| buf.cell((x, y)).map(|c| c.symbol().to_owned()))
        .collect()
}

fn find_row(buf: &Buffer, needle: &str) -> Option<u16> {
    (0..buf.area.height).find(|&y| row_text(buf, y).contains(needle))
}

fn symbol(buf: &Buffer, x: u16, y: u16) -> &str {
    buf.cell((x, y)).map_or("", |c| c.symbol())
}

fn style(buf: &Buffer, x: u16, y: u16) -> Style {
    buf.cell((x, y)).map_or_else(Style::default, |c| c.style())
}

fn find_x(buf: &Buffer, y: u16, glyph: &str) -> Option<u16> {
    (0..buf.area.width).find(|&x| symbol(buf, x, y) == glyph)
}

#[test]
fn framed_tool_uses_cyan_edge_and_faint_fill() {
    let mut state = state_with(
        vec![TranscriptItem::Tool {
            call_id: "c-1".to_owned(),
            at: "14:02:00".to_owned(),
            name: "search".to_owned(),
            arg: "billing/webhooks.ts".to_owned(),
            output: Some("ok".to_owned()),
            failed: false,
            started_ms: 0,
            ended_ms: Some(1000),
            open: false,
        }],
        Look::Void,
    );
    state.styles.tools = ToolsStyle::Framed;
    state.transcript = TranscriptMode::Verbose;
    let buf = render_buf(&mut state, 100, 24);
    let pal = Palette::for_look(Look::Void);
    let y = find_row(&buf, "search").unwrap_or_default();
    let x0 = find_x(&buf, y, "╭").unwrap_or_default();
    assert_eq!(symbol(&buf, x0, y), "╭");
    assert_eq!(style(&buf, x0, y).fg, Some(pal.edge(Hue::Cyan)));
    assert_eq!(style(&buf, x0 + 2, y + 1).bg, Some(pal.faint(Hue::Cyan)));
}

#[test]
fn diff_add_row_keeps_its_tint_after_the_tree_indent() {
    let mut state = state_with(
        vec![TranscriptItem::Tool {
            call_id: "c-1".to_owned(),
            at: "14:02:00".to_owned(),
            name: "edit".to_owned(),
            arg: "billing/webhooks.ts".to_owned(),
            output: Some("- old line\n+ new line\n same line".to_owned()),
            failed: false,
            started_ms: 0,
            ended_ms: Some(1000),
            open: false,
        }],
        Look::Void,
    );
    state.transcript = TranscriptMode::Detailed;
    let buf = render_buf(&mut state, 100, 24);
    let pal = Palette::for_look(Look::Void);
    let y = find_row(&buf, "new line").unwrap_or_default();
    let text_x = find_x(&buf, y, "n").unwrap_or_default();
    // The surface starts after the indent and fades to the right.
    let start = pal.glow(Hue::Add, 0.26);
    assert_eq!(style(&buf, 6, y).bg, Some(start));
    assert_ne!(style(&buf, 5, y).bg, Some(start));
    assert!(style(&buf, text_x, y).bg != Some(pal.bg) && style(&buf, text_x, y).bg != Some(start));
}

#[test]
fn a_message_stands_on_one_surface_with_a_row_above_and_below() {
    let mut state = state_with(
        vec![TranscriptItem::User {
            id: "m-1".to_owned(),
            at: "14:02".to_owned(),
            text: "hello world".to_owned(),
            steer: false,
        }],
        Look::Void,
    );
    let buf = render_buf(&mut state, 100, 24);
    let pal = Palette::for_look(Look::Void);
    let y = find_row(&buf, "hello world").unwrap_or_default();
    let x = find_x(&buf, y, "›").unwrap_or_default();
    let ground = |x, y| style(&buf, x, y).bg;
    assert_eq!(ground(2, y), Some(pal.glow(Hue::Acc, 0.22)));
    for x in [x, x + 5, x + 40] {
        assert!(ground(x, y) != Some(pal.bg));
        assert_eq!((ground(x, y - 1), ground(x, y + 1)), (ground(x, y), ground(x, y)));
    }
}

#[test]
fn session_frames_never_draw_a_left_bar() {
    for look in [Look::Void, Look::Paper, Look::Mono, Look::Term16] {
        for (width, height) in [(80_u16, 24_u16), (120, 40), (160, 48)] {
            let mut state = state_with(
                vec![
                    TranscriptItem::User {
                        id: "m-1".to_owned(),
                        at: "14:02".to_owned(),
                        text: "Make webhook retries safe.".to_owned(),
                        steer: false,
                    },
                    TranscriptItem::Thinking {
                        at: "14:02".to_owned(),
                        text: "retries come from the provider".to_owned(),
                        started_ms: 0,
                        ended_ms: Some(1000),
                        open: false,
                    },
                    TranscriptItem::Tool {
                        call_id: "c-1".to_owned(),
                        at: "14:02:00".to_owned(),
                        name: "run".to_owned(),
                        arg: "npm test".to_owned(),
                        output: Some("ok".to_owned()),
                        failed: false,
                        started_ms: 0,
                        ended_ms: Some(1000),
                        open: false,
                    },
                    TranscriptItem::Reply {
                        at: "14:02".to_owned(),
                        text: "Each webhook stores its event id **before** any work.".to_owned(),
                    },
                ],
                look,
            );
            state.view.pending_approval = Some(PendingApproval {
                number: 1,
                question: question("shell", "cargo test", &serde_json::Value::Null, false),
                open: false,
            });
            let buf = render_buf(&mut state, width, height);
            // A one-sided bar is a bar glyph stacked down one column; a single `▌` is the caret.
            for y in 1..buf.area.height {
                for x in 0..buf.area.width {
                    let bar = |yy| ["▌", "▎", "▍"].contains(&symbol(&buf, x, yy));
                    assert!(!(bar(y - 1) && bar(y)), "{look:?} {width}x{height} bar at ({x},{y})");
                }
            }
        }
    }
}

#[test]
fn colour_belongs_to_elements_and_never_to_the_ground_of_a_page() {
    for look in [Look::Void, Look::Paper] {
        let pal = Palette::for_look(look);
        let mut state = state_with(vec![TranscriptItem::note("a word on the canvas")], look);
        let buf = render_buf(&mut state, 100, 24);
        let y = find_row(&buf, "a word on").unwrap_or_default();
        assert!((0..60).all(|x| style(&buf, x, y).bg == Some(pal.bg)), "{look:?}");
        // The top row is an element, as on Home.
        assert_eq!(style(&buf, 0, 0).bg, Some(pal.glow(Hue::Acc, 0.2)));
        assert_eq!(style(&buf, 99, 0).bg, Some(pal.glow(Hue::Vio, 0.07)));
        for screen in [Screen::Onboarding, Screen::Home] {
            state.screen = screen;
            let buf = render_buf(&mut state, 160, 48);
            let empty = |x: &u16| symbol(&buf, *x, 45) == " ";
            let grounds = (1..159).filter(empty).map(|x| style(&buf, x, 45).bg);
            assert!(grounds.into_iter().all(|bg| bg == Some(pal.bg)), "{screen:?}");
        }
    }
}

#[test]
fn plain_looks_stay_plain() {
    for look in [Look::Mono, Look::Term16] {
        let mut state = state_with(vec![TranscriptItem::note("a word on plain ground")], look);
        let buf = render_buf(&mut state, 100, 24);
        let pal = Palette::for_look(look);
        let y = find_row(&buf, "a word on").unwrap_or_default();
        assert!((0..60).all(|x| style(&buf, x, y).bg == Some(pal.bg)), "{look:?}");
    }
}
