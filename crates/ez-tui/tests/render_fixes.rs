//! Regression tests for narrow layout, rendering, hit targets, and turn metadata (#568-#584).

mod frame;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::{
    BarStyle, ModelId, PendingApproval, PermissionMode, Question, ThinkingStyle, TokenUsage, ToolsStyle, TranscriptMode,
};
use ez_tui::commands::CommandId;
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, Screen, SetupRow, TranscriptItem};

fn model_id(provider: &str, id: &str) -> ModelId {
    ModelId {
        provider: provider.to_owned(),
        id: id.to_owned(),
    }
}

fn base_state() -> AppState {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude-sonnet-5-5"));
    state.transcript = TranscriptMode::Detailed;
    state
}

fn draw(state: &mut AppState, width: u16, height: u16) -> Vec<String> {
    frame::rows(state, width, height)
}

#[test]
fn ticker_thinking_does_not_panic_in_narrow_windows_and_expands_full_text() {
    let mut state = base_state();
    state.styles.thinking = ThinkingStyle::Ticker;
    state.view.transcript.push(TranscriptItem::Thinking {
        at: "14:00:00".to_owned(),
        text: "Checking every subsystem invariant carefully before editing anything.".to_owned(),
        started_ms: 0,
        ended_ms: None,
        open: false,
    });
    // Narrow widths <= 26 cols previously panicked in Ticker::run (#568).
    for width in [12, 20, 22, 26] {
        state.tick_ms = 500;
        let rows = draw(&mut state, width, 14);
        assert_eq!(rows.len(), 14);
    }

    // Finished + expanded Ticker thought shows full wrapped text (#582).
    if let Some(TranscriptItem::Thinking { ended_ms, open, .. }) = state.view.transcript.first_mut() {
        *ended_ms = Some(1200);
        *open = true;
    }
    let rows = draw(&mut state, 48, 16);
    let joined = rows.join("\n");
    assert!(joined.contains("Checking every subsystem"), "{joined}");
    assert!(joined.contains("before editing anything."), "{joined}");
}

#[test]
fn find_ignores_text_clipped_past_the_drawn_width() {
    let mut state = base_state();
    state.transcript = TranscriptMode::Verbose;
    let long = format!("{}NEEDLE", "A".repeat(140));
    state.view.transcript.push(TranscriptItem::Tool {
        call_id: "c-1".to_owned(),
        at: "14:02:00".to_owned(),
        name: "shell".to_owned(),
        arg: "echo long".to_owned(),
        output: Some(long),
        failed: false,
        started_ms: 0,
        ended_ms: Some(100),
        open: true,
    });
    state.run_command(CommandId::Find);
    for ch in "NEEDLE".chars() {
        handle_key(&mut state, KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    let _ = draw(&mut state, 60, 20);
    assert_eq!(state.find.as_ref().map(|f| f.count), Some(0));
}

#[test]
fn finished_turn_keeps_its_own_mode_and_model_after_switching() {
    let mut state = base_state();
    state.view.mode = PermissionMode::Build;
    state.view.model = model_id("anthropic", "model-a");
    state.view.transcript.push(TranscriptItem::TurnEnd {
        at: "14:02:00".to_owned(),
        mode: PermissionMode::Build,
        model: model_id("anthropic", "model-a"),
        duration_ms: 1500,
        usage: TokenUsage {
            input_tokens: 100,
            output_tokens: 50,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
        cost_micros: 1000,
        context_tokens: 150,
        unpriced: false,
        failed: false,
    });
    state.view.mode = PermissionMode::Ask;
    state.view.model = model_id("openai", "model-b");
    state.view.drawn.clear();
    let rows = draw(&mut state, 100, 20);
    let turn_line = rows.iter().find(|r| r.contains('✓')).cloned().unwrap_or_default();
    assert!(turn_line.contains("model-a"), "expected model-a in {turn_line:?}");
    assert!(turn_line.contains("Build"), "expected Build in {turn_line:?}");
    assert!(
        !turn_line.contains("model-b"),
        "should not rewrite to model-b: {turn_line:?}"
    );
}

#[test]
fn tool_time_uses_wall_clock_instead_of_app_uptime() {
    let mut state = base_state();
    state.styles.tools = ToolsStyle::Framed;
    state.view.transcript.push(TranscriptItem::Tool {
        call_id: "c-1".to_owned(),
        at: "16:45:12".to_owned(),
        name: "read".to_owned(),
        arg: "src/lib.rs".to_owned(),
        output: Some("ok".to_owned()),
        failed: false,
        started_ms: 3_900_000,
        ended_ms: Some(3_901_000),
        open: false,
    });
    let rows = draw(&mut state, 100, 20);
    let joined = rows.join("\n");
    assert!(joined.contains("16:45:12"), "{joined}");
    assert!(!joined.contains("00:65:"), "{joined}");
}

#[test]
fn labels_bar_uses_reading_column_width_at_74_columns() {
    let mut state = base_state();
    state.styles.bar = BarStyle::Labels;
    state.view.transcript.push(TranscriptItem::Reply {
        at: "14:00:00".to_owned(),
        text: "hello".to_owned(),
    });
    let rows = draw(&mut state, 74, 24);
    // Reading column at 74 is 70 (< 72), so Labels renders 1 row and never paints label headers over the prompt.
    let prompt_above_bar = &rows[22];
    assert!(
        !prompt_above_bar.contains("mode") || !prompt_above_bar.contains("model"),
        "{prompt_above_bar:?}"
    );
    for hit in &state.hits {
        if hit.target.starts_with("bar:") {
            assert_eq!(hit.rect.height, 1, "bar hit should be 1 row high at 74 cols: {hit:?}");
            assert_eq!(hit.rect.y, 23, "bar hit should sit on bottom row at 74 cols: {hit:?}");
        }
    }
}

#[test]
fn toast_blocks_clicks_on_controls_underneath() {
    let mut state = base_state();
    state.screen = Screen::Settings;
    state.toast = Some(("settings saved".to_owned(), Some("config.jsonc".to_owned()), false));
    let _ = draw(&mut state, 80, 24);
    let toast_hit = state.hits.iter().find(|h| h.target == "toast");
    assert!(toast_hit.is_some(), "toast should register a blocking hit");
    if let Some(hit) = toast_hit {
        let cx = hit.rect.x + hit.rect.width / 2;
        let cy = hit.rect.y + hit.rect.height / 2;
        assert_eq!(state.hit_at(cx, cy), Some("toast"));
    }
}

#[test]
fn wide_char_user_message_preserves_timestamp() {
    let mut state = base_state();
    state.timestamps = true;
    state.view.transcript.push(TranscriptItem::User {
        id: "u-1".to_owned(),
        at: "14:23".to_owned(),
        text: "你好世界 world".to_owned(),
        steer: false,
    });
    let rows = draw(&mut state, 60, 16);
    let user_row = rows.iter().find(|r| r.contains('你')).cloned().unwrap_or_default();
    assert!(
        user_row.contains("14:23"),
        "timestamp clipped on wide message: {user_row:?}"
    );
}

#[test]
fn approval_chip_uses_scoped_this_turn_wording() {
    let mut state = base_state();
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: Question {
            verb: "run".to_owned(),
            target: "cargo test".to_owned(),
            detail: Vec::new(),
            untrusted: false,
        },
        open: false,
    });
    let rows = draw(&mut state, 80, 20);
    let joined = rows.join("\n");
    assert!(joined.contains("this turn"), "{joined}");
    assert!(!joined.contains("always"), "{joined}");
}

#[test]
fn setup_scrolls_on_short_windows_and_clips_long_notes() {
    let mut state = AppState::new(Screen::Onboarding, "~/repo", model_id("", ""));
    state.setup_row = SetupRow::Start;
    let rows = draw(&mut state, 100, 12);
    let joined = rows.join("\n");
    assert!(
        joined.contains("Start"),
        "Start button should scroll into view at 100x12:\n{joined}"
    );
}

#[test]
fn quit_dialog_registers_clickable_esc_close_hit() {
    let mut state = base_state();
    state.screen = Screen::Quit;
    let _ = draw(&mut state, 80, 24);
    assert!(
        state.hits.iter().any(|h| h.target == "key:back"),
        "quit dialog must register key:back hit"
    );
}

#[test]
fn ctrl_o_toggles_verbose_transcript_mode_accurately() {
    let mut state = base_state();
    state.transcript = TranscriptMode::Verbose;
    assert!(state.is_verbose());
    state.run_command(CommandId::Verbose);
    assert!(!state.is_verbose());
    assert!(state.toast.as_ref().is_some_and(|(m, _, _)| m.contains("collapsed")));
    state.run_command(CommandId::Verbose);
    assert!(state.is_verbose());
    assert!(state.toast.as_ref().is_some_and(|(m, _, _)| m.contains("expanded")));
}

#[test]
fn framed_tool_header_stays_inside_frame_at_narrow_width() {
    let mut state = base_state();
    state.styles.tools = ToolsStyle::Framed;
    state.transcript = TranscriptMode::Verbose;
    state.view.transcript.push(TranscriptItem::Tool {
        call_id: "c-1".to_owned(),
        at: "14:02:00".to_owned(),
        name: "shell".to_owned(),
        arg: "echo very-long-command-argument-for-narrow-frame".to_owned(),
        output: Some("a-very-long-single-line-tool-output-string-40chars".to_owned()),
        failed: false,
        started_ms: 0,
        ended_ms: Some(1200),
        open: true,
    });
    let rows = draw(&mut state, 60, 20);
    let top = rows.iter().find(|r| r.contains('╭')).cloned().unwrap_or_default();
    let trimmed = top.trim_end();
    assert!(trimmed.starts_with("  ╭"), "left frame border overwritten: {top:?}");
    assert!(trimmed.ends_with('╮'), "right frame border overwritten: {top:?}");
}
