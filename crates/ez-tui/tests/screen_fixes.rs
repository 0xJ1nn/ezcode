//! Screens keep their information at narrow widths and after failed turns.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::{Look, PermissionMode};
use ez_models::ModelEntry;
use ez_protocol::{ChangedFile, Event, FileKind, MemberState, ModelId, TokenUsage};
use ez_tui::commands::CommandId;
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, FileDiff, Screen, SessionView, TranscriptItem};

mod frame;

fn model() -> ModelId {
    ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    }
}

fn session() -> AppState {
    AppState::new(Screen::Session, "~/checkout", model())
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn click(state: &mut AppState, target: &str) {
    let rect = state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == target)
        .map(|hit| hit.rect);
    assert!(rect.is_some(), "missing target {target}");
    if let Some(rect) = rect {
        handle_mouse(
            state,
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: rect.x + rect.width / 2,
                row: rect.y,
                modifiers: KeyModifiers::NONE,
            },
        );
    }
}

#[test]
fn an_empty_new_session_shows_the_tabs_of_the_other_sessions() {
    let mut state = session();
    state.view.id = "a".to_owned();
    state.view.title = "first tab".to_owned();
    state.view.member_state = MemberState::NeedsYou;
    state.view.transcript.push(TranscriptItem::note("body"));
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    assert!(state.view.is_empty());
    let rows = frame::rows(&mut state, 120, 40);
    assert!(rows[1].contains("first tab") && rows[1].contains('●'), "{}", rows[1]);
    assert!(state.hits.iter().any(|hit| hit.target == "tab:0"));
    assert!(state.hits.iter().any(|hit| hit.target == "tab:1"));
    click(&mut state, "tab:0");
    assert_eq!(state.view.title, "first tab");

    let mut single = session();
    let _ = frame::rows(&mut single, 120, 40);
    assert!(single.hits.iter().all(|hit| !hit.target.starts_with("tab:")));
}

fn many_tabs() -> AppState {
    let mut state = session();
    state.view.id = "s0".to_owned();
    state.view.title = "tab 0".to_owned();
    state.view.transcript.push(TranscriptItem::note("body 0"));
    for n in 1..8 {
        let mut view = SessionView::with_id(format!("s{n}"), "~/checkout", model(), PermissionMode::Build);
        view.title = format!("tab {n}");
        view.transcript.push(TranscriptItem::note(format!("body {n}")));
        state.open_tab(view);
    }
    state
}

#[test]
fn an_overflowing_tab_strip_always_draws_the_current_tab() {
    for entry in ez_tui::styles::tabs::STYLES.all {
        let mut state = many_tabs();
        state.styles.tabs = entry.choice;
        let rows = frame::rows(&mut state, 80, 24);
        assert!(state.hits.iter().any(|hit| hit.target == "tab:7"), "{:?}", entry.choice);
        if !matches!(entry.choice, ez_core::TabsStyle::Numbers) {
            assert!(
                state.hits.iter().any(|hit| hit.target == "tab:close"),
                "{:?}",
                entry.choice
            );
        }
        let drawn = state
            .hits
            .iter()
            .filter(|hit| {
                hit.target
                    .strip_prefix("tab:")
                    .is_some_and(|rest| rest.parse::<usize>().is_ok())
            })
            .count();
        let hidden = 8 - drawn;
        let target = format!("tab:hidden:{hidden}");
        let last = rows.len().min(1 + usize::from(entry.look.rows()));
        let strip = rows[1..last].join("\n");
        assert!(strip.contains("tab 7"), "{:?}: {strip}", entry.choice);
        assert!(strip.contains(&format!("+{hidden}")), "{:?}: {strip}", entry.choice);
        assert!(state.hits.iter().any(|hit| hit.target == target), "{:?}", entry.choice);
        click(&mut state, &target);
        assert_eq!(state.screen, Screen::Sessions, "{:?}", entry.choice);
    }
}

#[test]
fn key_hints_show_tab_and_run_again_and_quick_start_names_setup() {
    let mut settings = AppState::new(Screen::Settings, "~/checkout", model());
    let rows = frame::rows(&mut settings, 80, 24);
    let hint = rows.last().cloned().unwrap_or_default();
    assert!(hint.contains("tab") && hint.contains("change"), "{hint}");

    let mut doctor = AppState::new(Screen::Doctor, "~/checkout", model());
    let rows = frame::rows(&mut doctor, 60, 24);
    let hint = rows.last().cloned().unwrap_or_default();
    assert!(hint.contains("r") && hint.contains("run again"), "{hint}");

    let mut quick = AppState::new(Screen::QuickStart, "~/checkout", model());
    let rows = frame::rows(&mut quick, 120, 40);
    let hint = rows.last().cloned().unwrap_or_default();
    assert!(hint.contains("/setup") && hint.contains("customize"), "{hint}");
    press(&mut quick, KeyCode::Char('c'));
    assert_eq!((quick.screen, quick.view.input.as_str()), (Screen::QuickStart, "c"));
}

#[test]
fn an_unknown_context_window_leaves_the_bar_empty_and_says_so() {
    let mut state = AppState::new(
        Screen::Context,
        "~/checkout",
        ModelId {
            provider: "acme".to_owned(),
            id: "unknown-model".to_owned(),
        },
    );
    state.screen = Screen::Context;
    state.look = Look::Mono;
    state.view.context_tokens = 5_000;
    state.view.transcript.push(TranscriptItem::User {
        id: "m-1".to_owned(),
        at: String::new(),
        text: "x".repeat(4_000),
        steer: false,
    });
    let rows = frame::rows(&mut state, 120, 40);
    let text = rows.join("\n");
    assert!(text.contains("window not known"), "{text}");
    let bar = rows
        .iter()
        .find(|row| row.chars().filter(|ch| matches!(ch, '░' | '█')).count() > 40)
        .cloned()
        .unwrap_or_default();
    assert!(bar.contains('░') && !bar.contains('█'), "{bar}");
}

#[test]
fn hidden_queued_messages_are_counted_above_and_below() {
    let mut state = session();
    state.view.member_state = MemberState::Tool;
    state.view.transcript.push(TranscriptItem::note("working"));
    state.view.queued = (1..=6).map(|n| format!("queued {n}")).collect();
    state.queue_focus = Some(5);
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains("2 above"), "{screen}");
    assert!(!screen.contains("and 2 more"), "{screen}");
    state.queue_focus = Some(2);
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(screen.contains("and 2 more"), "{screen}");
}

#[test]
fn the_focused_queue_hint_keeps_every_key_at_60_columns() {
    let mut state = session();
    state.view.member_state = MemberState::Tool;
    state.view.transcript.push(TranscriptItem::note("working"));
    state.view.queued = vec!["one".to_owned()];
    state.queue_focus = Some(0);
    let rows = frame::rows(&mut state, 60, 24);
    let hint = rows
        .iter()
        .find(|row| row.contains("↑↓ pick"))
        .cloned()
        .unwrap_or_default();
    for word in ["x drop", "esc done", "e edit"] {
        assert!(hint.contains(word), "{word}: {hint}");
    }
}

#[test]
fn quit_outcomes_are_readable_at_60_columns() {
    let mut state = session();
    state.background = true;
    state.view.member_state = MemberState::Tool;
    state.view.transcript.push(TranscriptItem::note("working"));
    state.run_command(CommandId::Quit);
    let screen = frame::rows(&mut state, 60, 24).join("\n");
    for outcome in [
        "ez quits, the session continues",
        "ez quits, the session stops",
        "nothing stops, ez stays open",
    ] {
        assert!(screen.contains(outcome), "{outcome}: {screen}");
    }
    let low = frame::rows(&mut state, 60, 13).join("\n");
    let choices = state.hits.iter().filter(|hit| hit.target.starts_with("quit:")).count();
    assert_eq!(choices, 3, "{low}");
}

#[test]
fn escape_leaves_a_page_that_the_palette_opened_again() {
    let mut state = session();
    for screen in [Screen::Usage, Screen::Palette, Screen::Usage] {
        state.open_screen(screen);
    }
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);
}

#[test]
fn the_diff_action_row_fits_at_60_columns() {
    let mut state = session();
    state.screen = Screen::Diff;
    state.view.changes.update(vec![FileDiff {
        file: ChangedFile {
            path: "a.txt".to_owned(),
            kind: FileKind::Modified,
            added: 1,
            removed: 1,
        },
        diff: "@@ -1,1 +1,1 @@\n-a\n+b".to_owned(),
        changed_outside: false,
    }]);
    for approved in [false, true] {
        if approved {
            state.view.changes.approved.insert("a.txt".to_owned());
        }
        let rows = frame::rows(&mut state, 60, 24);
        let row = rows
            .iter()
            .find(|row| row.contains("two columns"))
            .cloned()
            .unwrap_or_default();
        assert!(row.trim_end().ends_with('│'), "{row}");
        assert!(state.hits.iter().any(|hit| hit.target == "diff:split"));
    }
}

#[test]
fn a_failed_turn_shows_a_cross_and_keeps_its_time_and_tokens() {
    let mut state = session();
    state.view.id = "s-1".to_owned();
    state.tick_ms = 0;
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "go".to_owned(),
        images: Vec::new(),
    });
    state.tick_ms = 1_500;
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-2".to_owned(),
        usage: TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
        truncated: false,
    });
    state.tick_ms = 2_000;
    state.apply_event(Event::SessionError {
        session_id: "s-1".to_owned(),
        message: "boom".to_owned(),
        retryable: false,
        retry_after_ms: None,
    });
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    let row = screen.lines().find(|line| line.contains("2.0s")).unwrap_or_default();
    assert!(row.contains("2.0s") && row.contains("150"), "{screen}");
    assert!(row.contains('✗') && !row.contains('✓'), "{row}");
}

fn window_entry(context_window: u64) -> ModelEntry {
    ModelEntry {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
        label: "Claude".to_owned(),
        address: None,
        format: None,
        context_window,
        input_per_million: None,
        output_per_million: None,
        cache_read_per_million: None,
        cache_write_per_million: None,
        local: false,
        supports_tools: true,
        max_input: None,
        reads_images: None,
        max_output: None,
        thinks: ez_models::Thinks::default(),
    }
}

#[test]
fn monochrome_bars_have_a_distinct_track() {
    let mut state = AppState::new(
        Screen::Usage,
        "~/checkout",
        ModelId {
            provider: "anthropic".to_owned(),
            id: "claude-sonnet-5-5".to_owned(),
        },
    );
    state.own_model = Some(window_entry(100_000));
    state.look = Look::Mono;
    state.view.usage = TokenUsage {
        input_tokens: 9_000,
        output_tokens: 700,
        cache_read_tokens: 3_000,
        cache_write_tokens: 0,
    };
    state.view.cost_usd = 0.25;
    state.view.context_tokens = 12_700;
    state.view.transcript.push(TranscriptItem::note("ready"));
    state.screen = Screen::Context;
    let context = frame::rows(&mut state, 120, 40).join("\n");
    assert!(context.contains('░') && context.contains('█'), "{context}");
    state.screen = Screen::Usage;
    let usage = frame::rows(&mut state, 120, 40).join("\n");
    assert!(usage.contains('·') && usage.contains('━'), "{usage}");
}

#[test]
fn scrollbars_stay_off_pane_corners_in_usage_and_doctor() {
    let mut usage = session();
    usage.screen = Screen::Usage;
    usage.view.usage = TokenUsage {
        input_tokens: 9_000,
        output_tokens: 700,
        cache_read_tokens: 3_000,
        cache_write_tokens: 0,
    };
    usage.view.context_tokens = 12_700;
    let rows = frame::rows(&mut usage, 80, 24);
    assert!(rows[1].ends_with('╮'), "{}", rows[1]);

    let mut doctor = AppState::new(Screen::Doctor, "~/checkout", model());
    doctor.screen = Screen::Doctor;
    for n in 0..8 {
        doctor
            .doctor_rows
            .push(("setup".to_owned(), format!("check {n}"), "pass", "ok".to_owned()));
    }
    let rows = frame::rows(&mut doctor, 80, 24);
    assert!(rows[6].ends_with('╮'), "{}", rows[6]);
}
