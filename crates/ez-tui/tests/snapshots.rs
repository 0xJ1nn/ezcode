//! `TestBackend` snapshot tests and invariant checks for `ez-tui`.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::{ApprovalReply, LayoutMode, Look, PermissionMode};
use ez_protocol::{MemberState, ModelId, TokenUsage};
use ez_tui::commands::{COMMANDS, CommandId, filter_commands};
use ez_tui::input::{handle_key, handle_mouse, osc52_sequence};
use ez_tui::layout::SizeTier;
use ez_tui::screens::render;
use ez_tui::store::{AppState, PendingApproval, Screen, TranscriptItem, UiAction};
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

fn sample_state(screen: Screen, look: Look) -> AppState {
    let mut state = AppState::new(
        screen,
        "~/checkout",
        ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
    );
    state.look = look;
    state.tick_ms = 1200;
    state.session_title = "billing webhooks".to_owned();
    state.context_percent = 42;
    state.member_state = MemberState::Thinking;
    state.usage = TokenUsage {
        input_tokens: 71_200,
        output_tokens: 9_800,
        cache_read_tokens: 43_000,
    };
    state.cost_usd = 0.25;
    state.sessions = vec![
        (
            "s-1".to_owned(),
            "billing webhooks".to_owned(),
            "claude-sonnet-5-5".to_owned(),
            7,
        ),
        (
            "s-2".to_owned(),
            "fix flaky test".to_owned(),
            "deepseek-chat".to_owned(),
            3,
        ),
    ];
    state.rewind_turns = vec![(1, "add webhook handler".to_owned()), (2, "add replay test".to_owned())];
    state.transcript = vec![
        TranscriptItem::User {
            at: "14:02".to_owned(),
            text: "Make webhook retries safe.".to_owned(),
        },
        TranscriptItem::Tool {
            call_id: "c-1".to_owned(),
            name: "edit".to_owned(),
            arg: "billing/webhooks.rs".to_owned(),
            output: Some("@@ -38,2 +38,3 @@\n   const evt = parse(body)\n- if (!evt) return\n+ if (await seen(evt.id)) return ok()\n+ await remember(evt.id)".to_owned()),
            failed: false,
            started_ms: 0,
            ended_ms: Some(1000),
        },
        TranscriptItem::Reply {
            at: "14:02".to_owned(),
            text: "Each webhook now stores its event id before mutating state.".to_owned(),
        },
    ];
    state.pending_approval = Some(PendingApproval {
        summary: "shell cargo test".to_owned(),
        untrusted: false,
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
    assert_eq!(state.permission_mode, PermissionMode::Ask);

    // Click the ›ez logo at (1, 0) to jump home.
    handle_mouse(
        &mut state,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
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

#[test]
fn interactive_dialogs_emit_expected_actions() {
    let mut state = sample_state(Screen::Session, Look::Void);
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert!(state.pending_approval.is_none());
    assert!(matches!(
        state.pending_actions.pop(),
        Some(UiAction::Approve(ApprovalReply::AllowAlways))
    ));

    state.pending_approval = Some(PendingApproval {
        summary: "untrusted action".to_owned(),
        untrusted: true,
    });
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert!(state.pending_approval.is_some());
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert!(matches!(
        state.pending_actions.pop(),
        Some(UiAction::Approve(ApprovalReply::Deny))
    ));

    state.screen = Screen::Models;
    state.tab = 0;
    state.selected = 1;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(state.screen, Screen::Session);
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::SwitchModel { .. }))
    );
    assert!(state.transcript.iter().any(|i| matches!(
        i,
        TranscriptItem::Notice { text } if text.contains("cache resets")
    )));

    state.screen = Screen::Settings;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert_eq!(state.look, Look::Paper);
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::SaveConfig { .. }))
    );

    state.screen = Screen::Loaders;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(
        state.screen,
        Screen::Loaders,
        "the gallery is a preview; enter picks nothing"
    );

    state.screen = Screen::Rewind;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(state.pending_actions.iter().any(|a| matches!(a, UiAction::RewindTo(2))));

    state.screen = Screen::Login;
    state.selected = 0;
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    for ch in ['s', 'k', '1'] {
        handle_key(&mut state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    handle_key(&mut state, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(state.pending_actions.iter().any(|a| matches!(
        a,
        UiAction::SaveKey { provider, key } if provider == "anthropic" && key == "sk1"
    )));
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
