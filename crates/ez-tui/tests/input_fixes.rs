//! Regression tests for Find capture, tabs, Home approvals, @files, mouse, dialogs, and Help (#549-#566, #573).

mod frame;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{
    ApprovalReply, KeyCheck, MemberState, ModelId, PendingApproval, PermissionMode, Plan, PlanState, PlanStep,
    Question, SavedSession, SessionAction, UiAction,
};
use ez_tui::commands::CommandId;
use ez_tui::input::{handle_key, handle_mouse, handle_paste};
use ez_tui::store::{AppState, Screen, TranscriptItem};

fn model_id(provider: &str, id: &str) -> ModelId {
    ModelId {
        provider: provider.to_owned(),
        id: id.to_owned(),
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(ch: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL)
}

fn alt(ch: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(ch), KeyModifiers::ALT)
}

fn click(button: MouseButton, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(button),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

#[test]
fn find_box_captures_keys_without_editing_prompt_or_stopping_turn() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.insert_input("keep this draft");
    state.view.member_state = MemberState::Thinking;
    state.run_command(CommandId::Find);

    handle_key(&mut state, key(KeyCode::Char('a')));
    handle_key(&mut state, key(KeyCode::Char('b')));
    handle_key(&mut state, key(KeyCode::Delete));
    handle_key(&mut state, ctrl('u'));
    handle_key(&mut state, ctrl('c'));
    handle_key(&mut state, key(KeyCode::Left));
    handle_key(&mut state, key(KeyCode::F(1)));

    assert_eq!(state.view.input, "keep this draft");
    assert_eq!(state.screen, Screen::Session);
    assert!(state.find.is_some());
    assert!(
        !state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(_, SessionAction::Cancel)))
    );
}

#[test]
fn closing_tab_with_unsent_draft_asks_once_before_discarding() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.insert_input("important draft");
    let id = state.view.id.clone();

    state.close_session();
    assert_eq!(state.view.id, id, "first close must protect unsent draft");
    assert!(state.toast.as_ref().is_some_and(|(m, _, _)| m.contains("draft")));

    state.tick_ms += 1_000;
    state.close_session();
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Close(closed) if closed == &id))
    );
}

#[test]
fn approval_and_retry_answers_work_on_home_too() {
    let mut state = AppState::new(Screen::Home, "~/repo", model_id("anthropic", "claude"));
    state.view.pending_approval = Some(PendingApproval {
        number: 7,
        question: Question {
            verb: "run".to_owned(),
            target: "cargo test".to_owned(),
            detail: Vec::new(),
            untrusted: false,
        },
        open: false,
    });
    let id = state.view.id.clone();
    state.insert_input("y");
    handle_key(&mut state, key(KeyCode::Enter));
    assert_eq!(
        state.pending_actions,
        [UiAction::Session(
            id,
            SessionAction::Approve(7, ApprovalReply::AllowOnce)
        )]
    );
}

#[test]
fn enter_sends_exact_or_bare_at_path_and_paste_requests_file_list() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    handle_paste(&mut state, "check @src/li");
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(_, SessionAction::ListFiles))),
        "pasting @word should request project files"
    );
    state.pending_actions.clear();
    state.clear_input();

    state.view.project_files = vec!["src/lib.rs".to_owned(), "src/main.rs".to_owned()];
    state.insert_input("inspect @src/lib.rs");
    handle_key(&mut state, key(KeyCode::Enter));
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(_, SessionAction::Prompt(t)) if t == "inspect @src/lib.rs")),
        "Enter on exact complete @path should send, not trap in completion"
    );

    state.pending_actions.clear();
    state.view.member_state = MemberState::Idle;
    state.insert_input("email @");
    handle_key(&mut state, key(KeyCode::Enter));
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(_, SessionAction::Prompt(t)) if t == "email @")),
        "Enter on bare @ should send without completing"
    );
}

#[test]
fn accepting_plan_marks_session_busy_immediately() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.view.transcript.push(TranscriptItem::Plan {
        id: "p-1".to_owned(),
        at: "14:00".to_owned(),
        plan: Plan {
            say: "Summary".to_owned(),
            steps: vec![PlanStep {
                text: "Step 1".to_owned(),
                file: None,
            }],
            check: "cargo test".to_owned(),
        },
        state: PlanState::Open,
    });
    state.insert_input("y");
    handle_key(&mut state, key(KeyCode::Enter));
    assert!(state.view.is_busy(), "BuildPlan must mark view busy");
}

#[test]
fn right_and_middle_clicks_do_not_trigger_primary_actions() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: Question {
            verb: "run".to_owned(),
            target: "ls".to_owned(),
            detail: Vec::new(),
            untrusted: false,
        },
        open: false,
    });
    let _ = frame::rows(&mut state, 80, 24);
    let hit = state.hits.iter().find(|h| h.target == "answer:y").cloned();
    assert!(hit.is_some(), "expected answer:y hit");
    if let Some(hit) = hit {
        handle_mouse(&mut state, click(MouseButton::Right, hit.rect.x, hit.rect.y));
        handle_mouse(&mut state, click(MouseButton::Middle, hit.rect.x, hit.rect.y));
    }
    assert!(state.pending_actions.is_empty());
}

#[test]
fn permissions_setting_changes_default_only_and_keeps_open_approval() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.view.mode = PermissionMode::Ask;
    state.default_mode = PermissionMode::Ask;
    state.view.pending_approval = Some(PendingApproval {
        number: 3,
        question: Question {
            verb: "run".to_owned(),
            target: "ls".to_owned(),
            detail: Vec::new(),
            untrusted: false,
        },
        open: false,
    });
    state.open_screen(Screen::Settings);
    state.selected = 4; // permissions row
    handle_key(&mut state, key(KeyCode::Enter));
    assert_ne!(state.default_mode, PermissionMode::Ask);
    assert_eq!(
        state.view.mode,
        PermissionMode::Ask,
        "current session mode must not change"
    );
    assert!(state.view.pending_approval.is_some(), "open approval must remain");
}

#[test]
fn sessions_consumes_alt_x_when_empty_and_esc_clears_search_first() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.sessions = vec![SavedSession {
        id: "s-1".to_owned(),
        title: "billing".to_owned(),
        folder: "/repo".to_owned(),
        model: "anthropic/claude".to_owned(),
        turns: 1,
        active_at: 100,
    }];
    state.run_command(CommandId::Sessions);
    state.query = "nomatch".to_owned();
    handle_key(&mut state, alt('x'));
    assert_eq!(
        state.screen,
        Screen::Sessions,
        "Alt+X on empty filtered Sessions must not open Usage"
    );

    handle_key(&mut state, key(KeyCode::Esc));
    assert_eq!(state.screen, Screen::Sessions, "first Esc should clear Sessions search");
    assert!(state.query.is_empty());

    handle_key(&mut state, key(KeyCode::Esc));
    assert_eq!(state.screen, Screen::Session, "second Esc closes Sessions");
}

#[test]
fn settings_keyless_providers_row_opens_login_on_enter() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.doctor_rows = vec![
        ("setup".to_owned(), "git".to_owned(), "pass", "ok".to_owned()),
        ("models".to_owned(), "openai".to_owned(), "info", "no key".to_owned()),
    ];
    state.open_screen(Screen::Settings);
    let _ = frame::rows(&mut state, 100, 30);
    // Row after PREFERENCES + ELEMENTS + 1 non-info doctor row is the keyless providers row.
    state.selected = ez_tui::preferences::PREFERENCES.len() + ez_tui::styles::ELEMENTS.len() + 1;
    handle_key(&mut state, key(KeyCode::Enter));
    assert_eq!(state.screen, Screen::Models);
}

#[test]
fn retryable_error_chips_are_clickable() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.view.transcript.push(TranscriptItem::Error {
        message: "rate limited".to_owned(),
        retryable: true,
    });
    let _ = frame::rows(&mut state, 80, 24);
    let retry_hit = state.hits.iter().find(|h| h.target == "answer:r").cloned();
    assert!(
        retry_hit.is_some(),
        "expected clickable answer:r hit on retryable error"
    );
    let id = state.view.id.clone();
    if let Some(hit) = retry_hit {
        handle_mouse(&mut state, click(MouseButton::Left, hit.rect.x, hit.rect.y));
    }
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(sid, SessionAction::Retry) if sid == &id))
    );
}

#[test]
fn connect_form_clears_error_on_any_edit_paste_or_valid_key_check() {
    let mut state = AppState::new(Screen::Models, "~/repo", model_id("anthropic", "claude"));
    state.connect = Some(ez_tui::store::connect::ConnectForm {
        provider: None,
        field: ez_tui::store::connect::ConnectField::Name,
        name: String::new(),
        address: String::new(),
        needs_address: true,
        error: Some("a name is needed".to_owned()),
        key: ez_tui::store::connect::KeyState::Typed,
        check: 0,
    });
    handle_key(&mut state, key(KeyCode::Char('a')));
    assert_eq!(state.connect.as_ref().and_then(|f| f.error.as_deref()), None);

    if let Some(form) = state.connect.as_mut() {
        form.field = ez_tui::store::connect::ConnectField::Key;
        form.error = Some("Paste a key first.".to_owned());
        form.key = ez_tui::store::connect::KeyState::Asked { then_save: false };
        form.check = 1;
    }
    state.key_checked(1, KeyCheck::Works);
    assert_eq!(state.connect.as_ref().and_then(|f| f.error.as_deref()), None);
}

#[test]
fn pasted_image_lands_in_requesting_session_after_tab_switch() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.view.transcript.push(TranscriptItem::Reply {
        at: "14:00".to_owned(),
        text: "first tab".to_owned(),
    });
    let first_id = state.view.id.clone();
    handle_key(&mut state, ctrl('v'));
    state.new_session();
    let second_id = state.view.id.clone();
    assert_ne!(first_id, second_id);

    state.insert_pasted_image("@/tmp/shot.png ");
    assert!(
        state.view.input.is_empty(),
        "new tab must not receive first tab's image"
    );
    state.open_session(&first_id);
    assert_eq!(state.view.input, "@/tmp/shot.png ");
}

#[test]
fn global_shortcut_preserves_models_filter_and_escape_stops_busy_turn_on_home() {
    let mut state = AppState::new(Screen::Session, "~/repo", model_id("anthropic", "claude"));
    state.run_command(CommandId::Models);
    state.query = "claude".to_owned();
    state.selected = 2;
    state.run_command(CommandId::Verbose);
    assert_eq!(state.query, "claude");
    assert_eq!(state.selected, 2);

    state.open_screen(Screen::Home);
    state.view.member_state = MemberState::Thinking;
    let id = state.view.id.clone();
    handle_key(&mut state, key(KeyCode::Esc));
    assert!(
        state
            .pending_actions
            .iter()
            .any(|a| matches!(a, UiAction::Session(sid, SessionAction::Cancel) if sid == &id))
    );
}

#[test]
fn help_lists_and_searches_key_only_shortcuts() {
    let mut state = AppState::new(Screen::Help, "~/repo", model_id("anthropic", "claude"));
    for needle in ["approve", "split", "previous match", "retry"] {
        state.query = needle.to_owned();
        let rows = frame::rows(&mut state, 100, 28);
        let joined = rows.join("\n");
        assert!(
            !joined.contains("Nothing fits."),
            "Help search for {needle:?} should match a shortcut:\n{joined}"
        );
    }
}
