//! Element style snapshots and the session loader invariant.

mod common;

use common::*;
use ez_core::{Look, Motion, StyleChoices};
use ez_protocol::{MemberState, ModelId, TokenUsage};
use ez_tui::kit::{Block, Line, put_segs};
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen, TranscriptItem};
use ez_tui::styles::DrawCtx;
use ez_tui::styles::bar;
use ez_tui::styles::thinking::ThinkingView;
use ez_tui::theme::{Hue, Palette};
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

#[test]
fn every_tabs_style_snapshots_at_80_and_120() {
    for choices in [
        StyleChoices {
            tabs: ez_core::TabsStyle::Folder,
            ..Default::default()
        },
        StyleChoices {
            tabs: ez_core::TabsStyle::Blocks,
            ..Default::default()
        },
        StyleChoices {
            tabs: ez_core::TabsStyle::Underline,
            ..Default::default()
        },
        StyleChoices {
            tabs: ez_core::TabsStyle::Numbers,
            ..Default::default()
        },
        StyleChoices {
            tabs: ez_core::TabsStyle::Boxes,
            ..Default::default()
        },
    ] {
        let style = ez_tui::styles::tabs_style(choices.tabs);
        let id = style_id(ez_tui::styles::TABS_STYLES, &choices);
        for width in [80_u16, 120_u16] {
            let height = style.rows() + 2;
            snapshot(&format!("tabs_{id}_{width}"), width, height, |buf| {
                let pal = Palette::for_look(Look::Void);
                let mut ctx = DrawCtx {
                    buf,
                    pal,
                    width,
                    tick_ms: 1200,
                    motion: Motion::Full,
                };
                let mut first = sample_tab(true, 1, '●', Hue::Acc);
                let second = sample_tab(false, 2, '·', Hue::Line);
                first.x = 2;
                first.y = 1;
                style.draw(&mut ctx, &first);
                let mut other = second;
                other.x = 2 + style.size(&first) + style.gap();
                other.y = 1;
                style.draw(&mut ctx, &other);
            });
        }
    }
}

#[test]
fn every_bar_style_snapshots_at_80_and_120() {
    let choices_list = [
        StyleChoices {
            bar: ez_core::BarStyle::Chips,
            ..Default::default()
        },
        StyleChoices {
            bar: ez_core::BarStyle::Mode,
            ..Default::default()
        },
        StyleChoices {
            bar: ez_core::BarStyle::Words,
            ..Default::default()
        },
        StyleChoices {
            bar: ez_core::BarStyle::Labels,
            ..Default::default()
        },
        StyleChoices {
            bar: ez_core::BarStyle::Prompt,
            ..Default::default()
        },
    ];
    for choices in choices_list {
        let style = ez_tui::styles::bar_style(choices.bar);
        let id = style_id(ez_tui::styles::BAR_STYLES, &choices);
        for width in [80_u16, 120_u16] {
            snapshot(&format!("bar_{id}_{width}"), width, 4, |buf| {
                let pal = Palette::for_look(Look::Void);
                let dials = sample_dials();
                let mut ctx = DrawCtx {
                    buf,
                    pal,
                    width,
                    tick_ms: 1200,
                    motion: Motion::Full,
                };
                if style.in_prompt() {
                    let segs = bar::dial_words(&dials, " · ", pal);
                    put_segs(ctx.buf, 2, 2, width, &segs);
                } else {
                    style.draw(&mut ctx, 1, 2, &dials);
                }
            });
        }
    }
}

#[test]
fn every_tokens_style_snapshots_at_80_and_120() {
    let choices_list = [
        StyleChoices {
            tokens: ez_core::TokensStyle::Line,
            ..Default::default()
        },
        StyleChoices {
            tokens: ez_core::TokensStyle::Chips,
            ..Default::default()
        },
        StyleChoices {
            tokens: ez_core::TokensStyle::Bar,
            ..Default::default()
        },
        StyleChoices {
            tokens: ez_core::TokensStyle::Trace,
            ..Default::default()
        },
        StyleChoices {
            tokens: ez_core::TokensStyle::Ledger,
            ..Default::default()
        },
    ];
    for choices in choices_list {
        let style = ez_tui::styles::tokens_style(choices.tokens);
        let id = style_id(ez_tui::styles::TOKENS_STYLES, &choices);
        for width in [80_u16, 120_u16] {
            snapshot(&format!("tokens_{id}_{width}"), width, 8, |buf| {
                let pal = Palette::for_look(Look::Void);
                let view = sample_token_view();
                let (run_blocks, end_blocks) = {
                    let ctx = DrawCtx {
                        buf,
                        pal,
                        width,
                        tick_ms: 1200,
                        motion: Motion::Full,
                    };
                    (style.run(&view, width, &ctx), style.end(&view, width, &ctx))
                };
                let mut blocks = run_blocks;
                blocks.push(Block::Line(Line {
                    segs: Vec::new(),
                    bg: None,
                    pad: 0,
                    from: 0,
                }));
                blocks.extend(end_blocks);
                render_blocks(buf, Rect::new(0, 0, width, 8), &blocks, pal);
            });
        }
    }
}

#[test]
fn every_tools_style_snapshots_at_80_and_120() {
    let choices_list = [
        StyleChoices {
            tools: ez_core::ToolsStyle::Framed,
            ..Default::default()
        },
        StyleChoices {
            tools: ez_core::ToolsStyle::Tree,
            ..Default::default()
        },
        StyleChoices {
            tools: ez_core::ToolsStyle::Cards,
            ..Default::default()
        },
        StyleChoices {
            tools: ez_core::ToolsStyle::Columns,
            ..Default::default()
        },
        StyleChoices {
            tools: ez_core::ToolsStyle::Badges,
            ..Default::default()
        },
    ];
    for choices in choices_list {
        let style = ez_tui::styles::tools_style(choices.tools);
        let id = style_id(ez_tui::styles::TOOLS_STYLES, &choices);
        for width in [80_u16, 120_u16] {
            snapshot(&format!("tools_{id}_{width}"), width, 10, |buf| {
                let pal = Palette::for_look(Look::Void);
                let view = sample_tool_view();
                let blocks = {
                    let ctx = DrawCtx {
                        buf,
                        pal,
                        width,
                        tick_ms: 1200,
                        motion: Motion::Full,
                    };
                    style.draw(&view, width, &ctx)
                };
                render_blocks(buf, Rect::new(0, 0, width, 10), &blocks, pal);
            });
        }
    }
}

#[test]
fn every_thinking_style_snapshots_at_80_and_120() {
    let choices_list = [
        StyleChoices {
            thinking: ez_core::ThinkingStyle::Full,
            ..Default::default()
        },
        StyleChoices {
            thinking: ez_core::ThinkingStyle::Ticker,
            ..Default::default()
        },
        StyleChoices {
            thinking: ez_core::ThinkingStyle::Framed,
            ..Default::default()
        },
        StyleChoices {
            thinking: ez_core::ThinkingStyle::Fading,
            ..Default::default()
        },
    ];
    for choices in choices_list {
        let style = ez_tui::styles::thinking_style(choices.thinking);
        let id = style_id(ez_tui::styles::THINKING_STYLES, &choices);
        for width in [80_u16, 120_u16] {
            snapshot(&format!("thinking_{id}_{width}"), width, 12, |buf| {
                let pal = Palette::for_look(Look::Void);
                let view = ThinkingView {
                    text: "Retries come from the provider resending the same event. If the handler records each event id before doing any work, a resend can return early. The signature is checked before parse, and event ids live in webhook_events, unique per provider.".to_owned(),
                    d: Some("4.2s".to_owned()),
                    run: true,
                    open: false,
                };
                let folded_view = ThinkingView {
                    run: false,
                    ..view.clone()
                };
                let (run_blocks, folded_blocks) = {
                    let ctx = DrawCtx {
                        buf,
                        pal,
                        width,
                        tick_ms: 1200,
                        motion: Motion::Full,
                    };
                    (style.run(&view, width, &ctx), style.folded(&folded_view, width, &ctx))
                };
                let mut blocks = run_blocks;
                blocks.push(Block::Line(Line {
                    segs: Vec::new(),
                    bg: None,
                    pad: 0,
                    from: 0,
                }));
                blocks.extend(folded_blocks);
                render_blocks(buf, Rect::new(0, 0, width, 12), &blocks, pal);
            });
        }
    }
}

#[test]
fn session_with_transcript_item_never_draws_a_loader_frame() {
    for phase in [
        MemberState::Idle,
        MemberState::Thinking,
        MemberState::Tool,
        MemberState::NeedsYou,
    ] {
        for (width, height) in [(80_u16, 24_u16), (120, 40), (160, 48)] {
            let mut state = AppState::new(
                Screen::Session,
                "~/checkout",
                ModelId {
                    provider: "anthropic".to_owned(),
                    id: "claude-sonnet-5-5".to_owned(),
                },
            );
            state.look = Look::Void;
            state.motion = Motion::Full;
            state.member_state = phase;
            state.session_title = "billing webhooks".to_owned();
            state.open_sessions[0].id = "s-1".to_owned();
            state.open_sessions[0].title = "billing webhooks".to_owned();
            state.transcript = vec![
                TranscriptItem::User {
                    at: "14:02".to_owned(),
                    text: "Make retries safe.".to_owned(),
                },
                TranscriptItem::Thinking {
                    at: "14:02".to_owned(),
                    text: "A resend carries the same event id.".to_owned(),
                    started_ms: 0,
                    ended_ms: Some(1200),
                    open: false,
                },
                TranscriptItem::Tool {
                    call_id: "c-1".to_owned(),
                    name: "edit".to_owned(),
                    arg: "billing/webhooks.ts".to_owned(),
                    output: Some("- old\n+ new".to_owned()),
                    failed: false,
                    started_ms: 0,
                    ended_ms: Some(1200),
                },
                TranscriptItem::Reply {
                    at: "14:02".to_owned(),
                    text: "Each webhook stores its event id first.".to_owned(),
                },
            ];
            state.usage = TokenUsage {
                input_tokens: 1200,
                output_tokens: 300,
                cache_read_tokens: 600,
            };
            state.cost_usd = 0.01;
            state.context_percent = 12;
            state.tick_ms = 0;
            let mut first = TestBackend::new(width, height).buffer().clone();
            render(&mut first, Rect::new(0, 0, width, height), &mut state);
            state.tick_ms = 1000;
            let mut second = TestBackend::new(width, height).buffer().clone();
            render(&mut second, Rect::new(0, 0, width, height), &mut state);
            let text = buffer_text(&first);
            assert!(!text.contains("crew"), "{phase:?} {width} drew a stage card");
            for y in 0..height {
                for x in 0..width {
                    let a = first.cell((x, y)).map_or(" ", |c| c.symbol());
                    let b = second.cell((x, y)).map_or(" ", |c| c.symbol());
                    if a != b {
                        let braille =
                            |s: &str| s.chars().all(|ch| ch == ' ' || ('\u{2800}'..='\u{28FF}').contains(&ch));
                        assert!(
                            braille(a) && braille(b),
                            "{phase:?} {width}x{height} loader changed at ({x},{y}): {a:?} -> {b:?}"
                        );
                    }
                }
            }
        }
    }
}
