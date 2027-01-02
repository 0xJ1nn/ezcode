//! Help, usage, the setup check, and the way back from a dialog.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_protocol::{ModelId, SavedSession, TokenUsage, UiAction};
use ez_tui::commands::{COMMANDS, CommandId, filter_commands};
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, Screen, TranscriptItem};

mod frame;

fn session() -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "scripted".to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.view.title = "billing webhooks".to_owned();
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn text(state: &mut AppState, w: u16, h: u16) -> String {
    frame::rows(state, w, h).join("\n")
}

#[test]
fn help_has_every_command_and_key_in_one_list_that_scrolls() {
    let mut state = session();
    state.screen = Screen::Help;
    let tall = text(&mut state, 120, 100);
    for spec in COMMANDS {
        let name = if spec.slash.is_empty() { spec.label } else { spec.slash };
        assert!(tall.contains(name), "missing {name}");
        assert!(tall.contains(spec.key), "missing key {} for {name}", spec.key);
        assert!(tall.contains(spec.description), "missing description for {name}");
    }
    for needle in ["new line", "earlier prompts", "shell command", "queue actions"] {
        assert!(tall.contains(needle), "missing {needle}: {tall}");
    }
    assert_eq!(
        filter_commands("alt+right").iter().map(|c| c.id).collect::<Vec<_>>(),
        [CommandId::NextTab]
    );

    let mut state = session();
    state.screen = Screen::Help;
    let top = text(&mut state, 80, 24);
    assert!(top.contains("next tab") && !top.contains("shell command"), "{top}");
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 24);
    assert!(end.contains("delete the picked session"), "{end}");
    press(&mut state, KeyCode::Home);
    let _ = text(&mut state, 80, 24);
    assert_eq!((state.selected, state.page_scroll), (0, 0));
    press(&mut state, KeyCode::End);
    for ch in "queue".chars() {
        press(&mut state, KeyCode::Char(ch));
    }
    assert_eq!(state.selected, 0, "typing a search starts at the top");
}

fn usage_state() -> AppState {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(Screen::Usage, "~/checkout", model);
    let usage = TokenUsage {
        input_tokens: 9_000,
        output_tokens: 700,
        cache_read_tokens: 3_000,
        cache_write_tokens: 0,
    };
    state.view.id = "s-1".to_owned();
    state.view.usage = usage;
    state.view.cost_usd = 0.25;
    state.view.context_tokens = 12_700;
    state.view.transcript = vec![
        TranscriptItem::User {
            id: "m-1".to_owned(),
            at: "14:02".to_owned(),
            text: "make retries safe".to_owned(),
            steer: false,
        },
        TranscriptItem::Reply {
            at: "14:02".to_owned(),
            text: "Done.".to_owned(),
        },
        TranscriptItem::TurnEnd {
            at: "14:02".to_owned(),
            mode: ez_protocol::PermissionMode::Build,
            model: ModelId {
                provider: "anthropic".to_owned(),
                id: "claude-sonnet-5-5".to_owned(),
            },
            duration_ms: 4_100,
            usage,
            cost_micros: 20_000,
            context_tokens: 12_700,
            unpriced: false,
            failed: false,
        },
    ];
    state
}

#[test]
fn usage_and_context_are_one_page_that_scrolls() {
    let mut state = usage_state();
    let parts = ["context", "tokens", "turn by turn", "prices"];
    let tall = text(&mut state, 120, 40);
    for part in parts {
        assert!(tall.contains(part), "missing {part}: {tall}");
    }
    let top = text(&mut state, 80, 16);
    assert!(top.contains("context") && !top.contains("prices"), "{top}");
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 16);
    assert!(end.contains("prices"), "{end}");
    press(&mut state, KeyCode::Home);
    assert_eq!(state.page_scroll, 0);
}

fn doctor_rows() -> Vec<(String, String, &'static str, String)> {
    let check = |group: &str, name: &str, status: &'static str, detail: &str| {
        (group.to_owned(), name.to_owned(), status, detail.to_owned())
    };
    vec![
        check("terminal", "truecolor", "pass", "Ghostty"),
        check("terminal", "size", "pass", "120x40"),
        check("terminal", "clipboard", "pass", "OSC 52"),
        check("setup", "keychain", "pass", "macOS keychain"),
        check("setup", "config", "warn", "some value in the config needs a hand"),
        check("models", "anthropic", "pass", "key found"),
        check("models", "openai", "pass", "key found"),
        check("models", "google", "fail", "no key yet"),
        check("models", "deepseek", "pass", "key found"),
        check("models", "openrouter", "fail", "no key yet"),
        check("git", "repo", "pass", "on main"),
        check("git", "remote", "pass", "origin"),
    ]
}

#[test]
fn the_setup_check_stands_below_the_settings() {
    let mut state = session();
    state.doctor_rows = doctor_rows();
    state.run_command(CommandId::Doctor);
    assert_eq!(state.screen, Screen::Settings);
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);
    let shown = text(&mut state, 80, 24);
    assert!(shown.contains("setup check"), "{shown}");
    assert!(shown.contains("some value in the config"), "{shown}");
    press(&mut state, KeyCode::Char('r'));
    assert_eq!(state.pending_actions.len(), 2);
    press(&mut state, KeyCode::Home);
    let top = text(&mut state, 80, 24);
    assert!(top.contains("› look"), "{top}");
}

fn saved(id: &str, title: &str) -> SavedSession {
    SavedSession {
        id: id.to_owned(),
        title: title.to_owned(),
        folder: "/work/checkout".to_owned(),
        model: "fake/scripted".to_owned(),
        turns: 1,
        active_at: 1,
    }
}

#[test]
fn overlays_opened_from_home_return_to_home_and_keep_home_behind() {
    for command in [
        CommandId::Sessions,
        CommandId::Usage,
        CommandId::Doctor,
        CommandId::Help,
    ] {
        let mut state = session();
        state.screen = Screen::Home;
        state.sessions = vec![saved("s-2", "from home")];
        state.view.transcript = vec![TranscriptItem::note("session transcript body")];
        state.run_command(command);
        assert_eq!(state.back.first(), Some(&Screen::Home), "{command:?}");
        if command == CommandId::Help {
            let open = text(&mut state, 120, 40);
            assert!(!open.lines().next().unwrap_or_default().contains('◧'), "{open}");
            assert!(!open.contains("session transcript body"), "{open}");
        }
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.screen, Screen::Home, "esc from {command:?}");
        assert!(state.back.is_empty());
    }
    let mut state = session();
    state.screen = Screen::Home;
    state.sessions = vec![saved("s-2", "from home")];
    state.run_command(CommandId::Help);
    handle_key(&mut state, KeyEvent::from(KeyCode::Esc));
    assert_eq!(state.screen, Screen::Home);

    let mut state = session();
    state.view.transcript = vec![TranscriptItem::note("session transcript body")];
    state.run_command(CommandId::Help);
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Session);
}

#[test]
fn placeholder_only_offers_resume_on_home() {
    let mut state = session();
    state.screen = Screen::Session;
    state.view.transcript.clear();
    state.sessions = vec![saved("s-2", "from home")];
    let empty = text(&mut state, 80, 24);
    assert!(empty.contains("Ask anything"), "{empty}");
    assert!(!empty.contains("press enter to resume the first session"), "{empty}");

    state.screen = Screen::Home;
    let home = text(&mut state, 80, 24);
    assert!(home.contains("press enter to resume the first session"), "{home}");
}

#[test]
fn toast_clears_its_box_over_other_panes() {
    let mut state = session();
    state.screen = Screen::Settings;
    state.toast = Some((
        "settings saved".to_owned(),
        Some("config.jsonc was written with the current look and styles".to_owned()),
        false,
    ));
    let rows = frame::rows(&mut state, 120, 40);
    let whole = rows.join("\n");
    assert!(whole.contains("settings saved"), "{whole}");
    assert!(!whole.contains("styles how a se╭"), "{whole}");
    // The toast box is 46 wide at the top right, starting one row below the header.
    let row = &rows[1];
    let box_row: String = row.chars().skip(73).take(46).collect();
    assert!(box_row.starts_with('╭') && box_row.ends_with('╮'), "{box_row:?}");
    assert!(box_row.chars().skip(1).take(44).all(|ch| ch == '─'), "{box_row:?}");
    let inside = &rows[2];
    assert_eq!(inside.chars().nth(73), Some('│'), "{inside}");
    assert_eq!(inside.chars().nth(118), Some('│'), "{inside}");
}

#[test]
fn a_search_that_finds_no_session_says_so() {
    let mut state = session();
    state.screen = Screen::Sessions;
    state.sessions = vec![saved("s-2", "billing webhooks")];
    state.query = "zzzz".to_owned();
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("Nothing fits."), "{screen}");
}
