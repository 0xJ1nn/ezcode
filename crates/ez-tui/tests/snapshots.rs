//! `TestBackend` snapshot tests and invariant checks for `ez-tui`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::{LayoutMode, Look, PermissionMode, Question};
use ez_models::ModelEntry;
use ez_protocol::{MemberState, ModelId, TokenUsage};
use ez_tui::commands::{COMMANDS, CommandId, filter_commands};
use ez_tui::input::{handle_key, handle_mouse, osc52_sequence};
use ez_tui::layout::SizeTier;
use ez_tui::screens::render;
use ez_tui::store::{AppState, FileEffect, PendingApproval, RewindPoint, SavedSession, Screen, TranscriptItem};
use ez_tui::theme::Palette;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

fn buffer_text(buf: &Buffer) -> String {
    let mut lines = Vec::with_capacity(usize::from(buf.area.height));
    for y in 0..buf.area.height {
        let mut line = String::with_capacity(usize::from(buf.area.width));
        for x in 0..buf.area.width {
            let symbol = buf.cell((x, y)).map_or(" ", |c| c.symbol());
            line.push_str(symbol);
        }
        lines.push(line);
    }
    lines.join("\n")
}

const NOW: u64 = 1_797_948_172;

fn saved(id: &str, title: &str, turns: u64, ago: u64) -> SavedSession {
    SavedSession {
        id: id.to_owned(),
        title: title.to_owned(),
        folder: "/work/checkout".to_owned(),
        model: "anthropic/claude-sonnet-5-5".to_owned(),
        turns,
        active_at: NOW - ago,
    }
}

fn sample_state(screen: Screen, look: Look) -> AppState {
    let mut state = AppState::new(
        screen,
        "~/checkout",
        ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
    );
    state.catalog.merge(vec![ModelEntry {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
        label: "Claude Sonnet 5.5".to_owned(),
        address: None,
        format: None,
        context_window: 1_000_000,
        input_per_million: Some(2.0),
        output_per_million: Some(10.0),
        cache_read_per_million: Some(0.1),
        cache_write_per_million: Some(2.5),
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: Some(128_000),
        thinks: ez_models::Thinks::default(),
    }]);
    state.look = look;
    state.tick_ms = 1200;
    state.view.title = "billing webhooks".to_owned();
    state.view.context_tokens = 84_000;
    state.view.branch = Some("main".to_owned());
    state.view.member_state = MemberState::Thinking;
    state.view.usage = TokenUsage {
        input_tokens: 71_200,
        output_tokens: 9_800,
        cache_read_tokens: 43_000,
        cache_write_tokens: 0,
    };
    state.view.cost_usd = 0.25;
    state.now_unix = NOW;
    state.view.id = "s-1".to_owned();
    state.sessions = vec![
        saved("s-1", "billing webhooks", 7, 4 * 60),
        saved("s-2", "fix flaky test", 3, 26 * 3600),
    ];
    state.view.rewind_points = vec![
        RewindPoint {
            turn: 0,
            label: String::new(),
            files: vec![
                (
                    "billing/webhooks.ts".to_owned(),
                    FileEffect::Undone { added: 18, removed: 4 },
                ),
                ("tests/replay.test.ts".to_owned(), FileEffect::Removed),
            ],
        },
        RewindPoint {
            turn: 1,
            label: "add webhook handler".to_owned(),
            files: vec![
                ("tests/replay.test.ts".to_owned(), FileEffect::Removed),
                ("billing/invoices.ts".to_owned(), FileEffect::Kept),
            ],
        },
        RewindPoint {
            turn: 2,
            label: "add replay test".to_owned(),
            files: Vec::new(),
        },
    ];
    state.view.transcript = vec![
        TranscriptItem::User { id: "m-1".to_owned(),
            at: "14:02".to_owned(),
            text: "Make webhook retries safe.".to_owned(),
            steer: false,
        },
        TranscriptItem::Tool {
            call_id: "c-1".to_owned(),
            name: "edit".to_owned(),
            arg: "billing/webhooks.rs".to_owned(),
            output: Some("@@ -38,2 +38,3 @@\n   const evt = parse(body)\n- if (!evt) return\n+ if (await seen(evt.id)) return ok()\n+ await remember(evt.id)".to_owned()),
            failed: false,
            started_ms: 0,
            ended_ms: Some(1000),
            open: false,
        },
        TranscriptItem::Reply {
            at: "14:02".to_owned(),
            text: "Each webhook now stores its event id before mutating state.".to_owned(),
        },
    ];
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: Question::new("shell", "cargo test", &serde_json::Value::Null, false),
        open: false,
    });
    state.doctor_rows = vec![
        (
            "terminal".to_owned(),
            "truecolor".to_owned(),
            "pass",
            "Ghostty".to_owned(),
        ),
        (
            "setup".to_owned(),
            "keychain".to_owned(),
            "pass",
            "macOS keychain".to_owned(),
        ),
    ];
    state
}

#[test]
fn command_registry_has_key_click_target_and_palette_entry() {
    assert!(!COMMANDS.is_empty());
    let all = filter_commands("");
    assert_eq!(all.len(), COMMANDS.len());
    for cmd in COMMANDS {
        assert!(!cmd.key.trim().is_empty(), "{:?} missing key", cmd.id);
        assert!(!cmd.click_target.trim().is_empty(), "{:?} missing click_target", cmd.id);
        assert!(!cmd.label.trim().is_empty(), "{:?} missing label", cmd.id);
    }
}

#[test]
fn palette_colors_match_design_tokens() {
    let void = Palette::for_look(Look::Void);
    assert_eq!(void.bg, Color::Rgb(0x05, 0x05, 0x05));
    assert_eq!(void.acc, Color::Rgb(0x5b, 0x8c, 0xff));
    let paper = Palette::for_look(Look::Paper);
    assert_eq!(paper.bg, Color::Rgb(0xff, 0xff, 0xff));
    assert_eq!(paper.acc, Color::Rgb(0x1f, 0x4f, 0xe6));
    let t16 = Palette::for_look(Look::Term16);
    assert_eq!(t16.bg, Color::Black);
    assert_eq!(t16.acc, Color::Blue);
}

#[test]
fn adaptive_breakpoints_respect_width_and_user_override() {
    assert_eq!(SizeTier::resolve(80, LayoutMode::Auto), SizeTier::Narrow);
    assert_eq!(SizeTier::resolve(120, LayoutMode::Auto), SizeTier::Medium);
    assert_eq!(SizeTier::resolve(160, LayoutMode::Auto), SizeTier::Wide);
    assert_eq!(SizeTier::resolve(160, LayoutMode::Compact), SizeTier::Narrow);
    assert_eq!(SizeTier::resolve(120, LayoutMode::Wide), SizeTier::Wide);
}

#[test]
fn all_screens_render_cleanly_across_sizes_and_looks() {
    let screens = [
        Screen::Intro,
        Screen::QuickStart,
        Screen::Onboarding,
        Screen::Home,
        Screen::Session,
        Screen::Palette,
        Screen::Models,
        Screen::Login,
        Screen::Sessions,
        Screen::Rewind,
        Screen::Usage,
        Screen::Context,
        Screen::Settings,
        Screen::Loaders,
        Screen::Keys,
        Screen::Doctor,
        Screen::Quit,
        Screen::ExitRecap,
    ];
    for screen in screens {
        for (w, h) in [(80_u16, 24_u16), (120, 40), (160, 48)] {
            for look in [Look::Void, Look::Paper, Look::Mono, Look::Term16] {
                let mut state = sample_state(screen, look);
                let backend = TestBackend::new(w, h);
                let mut buf = backend.buffer().clone();
                render(&mut buf, Rect::new(0, 0, w, h), &mut state);
                let text = buffer_text(&buf);
                assert!(
                    !text.to_lowercase().contains("free only"),
                    "{screen:?} leaked Free only"
                );
                assert!(
                    !text.to_lowercase().contains("any model. any crew"),
                    "{screen:?} leaked old tagline"
                );
            }
        }
    }
}

#[test]
fn keys_mouse_and_osc52_work() {
    let mut state = sample_state(Screen::Session, Look::Void);
    let mut buf = TestBackend::new(120, 40).buffer().clone();
    render(&mut buf, Rect::new(0, 0, 120, 40), &mut state);

    handle_key(&mut state, KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert_eq!(state.screen, Screen::Palette);

    handle_key(&mut state, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert_eq!(state.screen, Screen::Session);

    handle_key(&mut state, KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(state.view.mode, PermissionMode::Auto);

    // Click the ›ez logo at (5, 0) to jump home.
    handle_mouse(
        &mut state,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 5,
            row: 0,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(state.screen, Screen::Home);
    assert_eq!(state.last_command, Some(CommandId::Home));

    assert_eq!(osc52_sequence("hi"), "\x1b]52;c;aGk=\x07");
}

#[test]
fn writes_session_and_home_snapshots_when_requested() {
    let snap_dir = format!("{}/tests/snapshots", env!("CARGO_MANIFEST_DIR"));
    let _ = std::fs::create_dir_all(&snap_dir);
    for (name, screen, w, h, look) in [
        ("session_80x24_void", Screen::Session, 80_u16, 24_u16, Look::Void),
        ("session_120x40_void", Screen::Session, 120, 40, Look::Void),
        ("session_160x48_void", Screen::Session, 160, 48, Look::Void),
        ("home_120x40_void", Screen::Home, 120, 40, Look::Void),
        ("models_120x40_void", Screen::Models, 120, 40, Look::Void),
        ("session_120x40_paper", Screen::Session, 120, 40, Look::Paper),
    ] {
        let mut state = sample_state(screen, look);
        let mut buf = TestBackend::new(w, h).buffer().clone();
        render(&mut buf, Rect::new(0, 0, w, h), &mut state);
        let path = format!("{snap_dir}/{name}.txt");
        if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !std::path::Path::new(&path).exists() {
            let _ = std::fs::write(&path, format!("{}\n", buffer_text(&buf)));
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(buffer_text(&buf), expected.trim_end_matches('\n'), "{name}");
        if let Some(dir) = std::env::var_os("EXPORT_TUI_HTML") {
            let dir = std::path::PathBuf::from(dir);
            let _ = std::fs::create_dir_all(&dir);
            let html = buffer_to_html(&buf, look);
            let _ = std::fs::write(dir.join(format!("{name}.html")), html);
        }
    }
}

fn buffer_to_html(buf: &Buffer, look: Look) -> String {
    let default_bg = match look {
        Look::Void | Look::Mono => "#050505",
        Look::Paper => "#ffffff",
        Look::Term16 => "#000000",
    };
    let mut out = format!(
        "<pre class=\"term\" style=\"margin:0;background:{default_bg};font-family:'Geist Mono',ui-monospace,monospace;line-height:1.25;white-space:pre;padding:.6em .8em;font-variant-ligatures:none;font-kerning:none;\">"
    );
    for y in 0..buf.area.height {
        let mut x = 0;
        while x < buf.area.width {
            let Some(cell) = buf.cell((x, y)) else {
                x += 1;
                continue;
            };
            let style = cell.style();
            let fg = color_hex(style.fg.unwrap_or(Color::White), look, true);
            let bg = color_hex(style.bg.unwrap_or(Color::Black), look, false);
            let bold = style.add_modifier.contains(ratatui::style::Modifier::BOLD);
            let mut text = String::new();
            while x < buf.area.width {
                let Some(next) = buf.cell((x, y)) else {
                    break;
                };
                if next.style() != style {
                    break;
                }
                for ch in next.symbol().chars() {
                    match ch {
                        '<' => text.push_str("&lt;"),
                        '>' => text.push_str("&gt;"),
                        '&' => text.push_str("&amp;"),
                        _ => text.push(ch),
                    }
                }
                x += 1;
            }
            let fw = if bold { "font-weight:600;" } else { "" };
            out.push_str(&format!(
                "<span style=\"color:{fg};background:{bg};{fw}\">{text}</span>"
            ));
        }
        if y + 1 < buf.area.height {
            out.push('\n');
        }
    }
    out.push_str("</pre>");
    out
}

fn color_hex(color: Color, look: Look, is_fg: bool) -> String {
    match color {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Black => "#000000".to_owned(),
        Color::Gray => "#e5e5e5".to_owned(),
        Color::DarkGray => "#7f7f7f".to_owned(),
        Color::Blue => "#5c5cff".to_owned(),
        Color::Green => "#00cd00".to_owned(),
        Color::Yellow => "#cdcd00".to_owned(),
        Color::Red => "#cd0000".to_owned(),
        Color::Magenta => "#cd00cd".to_owned(),
        Color::LightMagenta => "#ff00ff".to_owned(),
        Color::Cyan => "#00cdcd".to_owned(),
        Color::White => "#ffffff".to_owned(),
        _ => match (look, is_fg) {
            (Look::Paper, true) => "#0a0a0a".to_owned(),
            (Look::Paper, false) => "#ffffff".to_owned(),
            (_, true) => "#f4f4f4".to_owned(),
            (_, false) => "#050505".to_owned(),
        },
    }
}
