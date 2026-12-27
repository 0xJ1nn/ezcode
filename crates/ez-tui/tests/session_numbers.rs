//! Compact, rewind, effort, commit, rewind selection and model number behavior.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_models::{Catalog, Effort, ModelEntry};
use ez_protocol::{ChangedFile, Event, FileKind, MemberState, ModelId, TokenUsage};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::kit::fmt_short;
use ez_tui::store::{AppState, FileEffect, RewindPoint, Screen, SessionAction, TranscriptItem, UiAction};

mod frame;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.view.transcript.push(TranscriptItem::note("ready"));
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn text(state: &mut AppState, w: u16, h: u16) -> String {
    frame::rows(state, w, h).join("\n")
}

fn told(action: SessionAction) -> UiAction {
    UiAction::Session("s-1".to_owned(), action)
}

fn usage(input: u64, cached: u64, output: u64) -> TokenUsage {
    TokenUsage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cached,
        cache_write_tokens: 0,
    }
}

fn run_turn(state: &mut AppState, id: &str, text: &str, usage: TokenUsage) {
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: id.to_owned(),
        text: text.to_owned(),
        images: Vec::new(),
    });
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "reply".to_owned(),
        usage,
        truncated: false,
    });
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Idle,
    });
}

fn billing_session() -> AppState {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state
}

#[test]
fn rewinding_resets_usage_and_turns_to_what_is_left() {
    let mut state = billing_session();
    run_turn(&mut state, "m-1", "one", usage(1_000, 500, 200));
    assert!(state.view.usage.output_tokens == 200);
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 0,
        message_id: "m-1".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert_eq!(state.view.usage.output_tokens, 0);
    assert_eq!(state.view.context_tokens, 0);
    assert!(!state.view.turn_active && !state.view.is_busy());
    state.screen = Screen::Usage;
    for (w, h) in [(120_u16, 40_u16), (80, 24)] {
        let screen = text(&mut state, w, h);
        assert!(screen.contains("No usage yet."), "{w}x{h}: {screen}");
        assert!(!screen.contains("still running"), "{w}x{h}: {screen}");
    }

    let mut state = billing_session();
    run_turn(&mut state, "m-1", "one", usage(1_000, 500, 200));
    let first = state.view.usage;
    let second = usage(2_000, 0, 300);
    run_turn(&mut state, "m-2", "two", second);
    assert_eq!(state.view.usage.input_tokens, first.input_tokens + second.input_tokens);
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 1,
        message_id: "m-2".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert_eq!(state.view.usage.input_tokens, first.input_tokens);
    assert_eq!(state.view.usage.cache_read_tokens, first.cache_read_tokens);
    assert_eq!(state.view.usage.output_tokens, first.output_tokens);
    assert_eq!(
        state.view.context_tokens,
        first.input_tokens + first.cache_read_tokens + first.output_tokens
    );
    state.screen = Screen::Usage;
    let screen = text(&mut state, 120, 40);
    assert!(!screen.contains("still running"), "{screen}");
    assert!(screen.contains("turn 1"), "{screen}");
    assert!(!screen.contains("turn 2"), "{screen}");
}

#[test]
fn rewinding_keeps_last_step_context_summary_and_price_state() {
    let mut state = billing_session();
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "one".to_owned(),
        images: Vec::new(),
    });
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "r-1".to_owned(),
        usage: usage(10_000, 2_000, 100),
        truncated: false,
    });
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "r-2".to_owned(),
        usage: usage(500, 100, 50),
        truncated: false,
    });
    state.apply_event(Event::Status {
        session_id: "s-1".to_owned(),
        member: "solo".to_owned(),
        state: MemberState::Idle,
    });
    assert_eq!(state.view.context_tokens, 650, "the last step decides the context");

    run_turn(&mut state, "m-2", "two", usage(2_000, 0, 300));
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 1,
        message_id: "m-2".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert_eq!(state.view.context_tokens, 650, "not the sum of every step's input");
}

#[test]
fn rewinding_across_compaction_restores_summary_only_while_it_survives() {
    let mut state = billing_session();
    run_turn(&mut state, "m-1", "one", usage(1_000, 500, 200));
    let summary = "we counted the webhooks ".repeat(20);
    let summary_tokens = (summary.len() as u64).div_ceil(4);
    state.apply_event(Event::SessionCompacted {
        session_id: "s-1".to_owned(),
        summary,
        kept: 0,
        prompt: None,
        prompt_images: Vec::new(),
    });
    run_turn(&mut state, "m-2", "two", usage(2_000, 0, 300));
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 1,
        message_id: "m-2".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert_eq!(state.view.context_summary_tokens, summary_tokens);
    assert_eq!(state.view.context_tokens, summary_tokens);
    assert!(state.view.context_from < state.view.transcript.len());

    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 0,
        message_id: "m-1".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert_eq!(state.view.context_summary_tokens, 0);
    assert_eq!(state.view.context_tokens, 0);
    assert_eq!(state.view.context_from, 0);
}

#[test]
fn rewinding_away_an_unpriced_turn_clears_unpriced() {
    let mut state = session();
    run_turn(&mut state, "m-1", "one", usage(100, 0, 10));
    assert!(state.view.unpriced);
    state.apply_event(Event::SessionRewound {
        session_id: "s-1".to_owned(),
        turn: 0,
        message_id: "m-1".to_owned(),
        restored: Vec::new(),
        kept: Vec::new(),
    });
    assert!(!state.view.unpriced);
    assert_eq!(state.view.cost(), None);
}

#[test]
fn effort_is_not_cycled_or_saved_on_a_model_without_levels() -> std::io::Result<()> {
    let mut state = session();
    let saved = std::env::temp_dir().join(format!("ez-effort-list-{}.json", std::process::id()));
    std::fs::write(&saved, r#"{"models":[],"providers":[]}"#)?;
    state.catalog = Catalog::load(Some(&saved), None);
    std::fs::remove_file(&saved)?;
    let before = state.effort;
    state.run_command(CommandId::Effort);
    assert_eq!(state.effort, before);
    assert!(state.pending_actions.is_empty());
    let (message, hint, _) = state.toast.clone().unwrap_or_default();
    assert_eq!(message, "effort not changed");
    assert_eq!(hint.as_deref(), Some("scripted has no effort levels"));
    state.run_command(CommandId::Effort);
    assert_eq!(state.effort, before);
    assert!(state.pending_actions.is_empty());
    Ok(())
}

#[test]
fn effort_changes_before_the_list_of_models_is_here() {
    let mut state = session();
    state.run_command(CommandId::Effort);
    assert_eq!(state.effort, Effort::High);
    assert_eq!(state.toast, Some(("effort: high".to_owned(), None, false)));
    assert_eq!(state.pending_actions.len(), 1, "the level is saved");
}

#[test]
fn commit_without_changes_says_so_and_does_not_send_a_prompt() {
    let mut state = session();
    state.run_command(CommandId::Commit);
    assert!(state.pending_actions.is_empty());
    let toast = state.toast.clone().unwrap_or_default();
    assert_eq!(toast.0, "nothing to commit");
    assert_eq!(toast.1.as_deref(), Some("no changes in this session"));

    state.view.files = vec![ChangedFile {
        path: "src/main.rs".to_owned(),
        kind: FileKind::Modified,
        added: 1,
        removed: 0,
    }];
    state.run_command(CommandId::Commit);
    assert!(matches!(
        state.pending_actions.last(),
        Some(UiAction::Session(id, SessionAction::Prompt(prompt)))
            if id == "s-1" && prompt.contains("Commit the changes")
    ));
}

fn point(turn: u64, label: &str) -> RewindPoint {
    RewindPoint {
        turn,
        label: label.to_owned(),
        files: vec![("a.rs".to_owned(), FileEffect::Removed)],
    }
}

#[test]
fn rewind_opens_at_the_current_session_and_requires_picking_earlier() {
    let mut state = session();
    state.view.rewind_points = vec![point(0, ""), point(1, "one"), point(2, "two")];
    state.run_command(CommandId::Rewind);
    assert_eq!(state.selected, 0);
    assert_eq!(state.pending_actions.last(), Some(&told(SessionAction::ListRewind)));
    state.view.rewind_points = vec![point(0, ""), point(1, "one"), point(2, "two")];
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Rewind);
    assert!(
        !state
            .pending_actions
            .iter()
            .any(|action| matches!(action, UiAction::Session(_, SessionAction::RewindTo(_))))
    );
    press(&mut state, KeyCode::Down);
    assert_eq!(state.selected, 1);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Session);
    assert!(state.pending_actions.contains(&told(SessionAction::RewindTo(1))));
}

#[test]
fn rewind_stays_line_is_clipped_at_the_dialog_edge() {
    let mut state = session();
    state.view.cwd = "~/a-folder-with-a-name-far-longer-than-the-dialog-side-panel-allows".to_owned();
    state.view.rewind_points = vec![point(0, ""), point(1, "one")];
    state.selected = 1;
    state.screen = Screen::Rewind;
    let rows = frame::rows(&mut state, 120, 40);
    let stays = rows
        .iter()
        .find(|row| row.contains("files git ignores"))
        .cloned()
        .unwrap_or_default();
    assert!(stays.contains('…'), "{stays}");
}

fn own(context_window: u64) -> ModelEntry {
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
        released: None,
    }
}

#[test]
fn a_configured_context_window_wins_over_the_catalog() {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.own_model = Some(own(42_000));
    state.keep_own_model();
    assert_eq!(state.context_window(), Some(42_000));
    state.view.context_tokens = 4_200;
    assert_eq!(state.context_share(), Some(0.1));
}

#[test]
fn login_footer_switches_to_save_and_cancel_while_editing() {
    let mut state = session();
    state.screen = Screen::Login;
    state.selected = 0;
    let before = frame::rows(&mut state, 120, 40);
    let footer = before.last().cloned().unwrap_or_default();
    assert!(footer.contains("add key"), "{footer}");
    state.screen = Screen::Session;
    state.needs_key(
        state.view.id.clone(),
        "anthropic",
        "No API key for `anthropic`.".to_owned(),
    );
    let editing = frame::rows(&mut state, 120, 40);
    let footer = editing.last().cloned().unwrap_or_default();
    assert!(footer.contains("save") && footer.contains("cancel"), "{footer}");
}

#[test]
fn compacted_context_shows_the_summary_and_its_tokens() {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Context, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    let summary = "we counted the webhooks ".repeat(20);
    let tokens = (summary.len() as u64).div_ceil(4);
    state.apply_event(Event::SessionCompacted {
        session_id: "s-1".to_owned(),
        summary,
        kept: 0,
        prompt: None,
        prompt_images: Vec::new(),
    });
    assert_eq!(
        (state.view.context_summary_tokens, state.view.context_tokens),
        (tokens, tokens)
    );
    assert!(tokens > 0);
    for (w, h) in [(120_u16, 40_u16), (80, 24)] {
        let screen = text(&mut state, w, h);
        assert!(!screen.contains("Nothing in it yet."), "{w}x{h}: {screen}");
        assert!(screen.contains("summary"), "{w}x{h}: {screen}");
        assert!(screen.contains("compacted conversation"), "{w}x{h}: {screen}");
        assert!(screen.contains(&fmt_short(tokens)), "{w}x{h}: {screen}");
    }
}
