//! Command list filtering, keys, mouse clicks, help coverage and snapshots.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_protocol::{ModelId, SessionAction, UiAction};
use ez_tui::commands::{COMMANDS, slash_matches};
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen, TranscriptItem};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn new_state(screen: Screen) -> AppState {
    let model = ModelId {
        provider: "fake".to_owned(),
        id: "fake".to_owned(),
    };
    let mut state = AppState::new(screen, "~/demo", model);
    state.view.transcript = vec![TranscriptItem::User {
        id: "m-1".to_owned(),
        at: "14:02".to_owned(),
        text: "Make webhook retries safe.".to_owned(),
        steer: false,
    }];
    state
}

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::new(code, KeyModifiers::NONE));
}

fn type_text(state: &mut AppState, text: &str) {
    for ch in text.chars() {
        press(state, KeyCode::Char(ch));
    }
}

fn buffer_text(buf: &Buffer) -> String {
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

fn render_text(state: &mut AppState, w: u16, h: u16) -> String {
    let backend = TestBackend::new(w, h);
    let mut buf = backend.buffer().clone();
    render(&mut buf, Rect::new(0, 0, w, h), state);
    buffer_text(&buf)
}

fn click(state: &mut AppState, target: &str) {
    let rect = state.hits.iter().find(|hit| hit.target == target).map(|hit| hit.rect);
    assert!(rect.is_some(), "missing click target {target}");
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
fn every_slash_command_appears_in_the_list_and_help_and_runs() {
    for spec in COMMANDS.iter().filter(|spec| !spec.slash.is_empty()) {
        let mut list_state = new_state(Screen::Session);
        type_text(&mut list_state, spec.slash);
        let text = render_text(&mut list_state, 120, 40);
        assert!(text.contains(spec.slash), "list missing {}: {text}", spec.slash);
        assert!(
            text.contains(spec.description),
            "list missing description for {}",
            spec.slash
        );
        press(&mut list_state, KeyCode::Enter);
        assert_eq!(list_state.last_command, Some(spec.id), "running {}", spec.slash);
        assert!(list_state.view.input.is_empty());

        let mut help_state = new_state(Screen::Help);
        let help = render_text(&mut help_state, 120, 100);
        let name = if spec.slash.is_empty() { spec.label } else { spec.slash };
        assert!(help.contains(name), "help missing {name}: {help}");
        assert!(
            help.contains(spec.description),
            "help missing description for {name}: {help}"
        );
    }
}

#[test]
fn shift_tab_is_shown_only_beside_cycle_mode() {
    let mut state = new_state(Screen::Help);
    let text = render_text(&mut state, 120, 40);
    let shown: Vec<&str> = text
        .lines()
        .filter(|line| line.contains('│') && line.contains("shift+tab"))
        .collect();
    assert!(matches!(shown[..], [line] if line.contains("cycle mode")), "{text}");
}

#[test]
fn help_describes_ctrl_c_accurately() {
    let mut state = new_state(Screen::Help);
    let text = render_text(&mut state, 120, 100);
    assert!(text.contains("clear, stop, or twice to leave"), "{text}");
    assert!(!text.contains("clear, then stop, then quit"), "{text}");
}

#[test]
fn the_list_filters_start_of_name_first_then_name_or_description() {
    assert_eq!(slash_matches("mod")[0].slash, "/models");
    let saved: Vec<&str> = slash_matches("saved").iter().map(|c| c.slash).collect();
    assert_eq!(saved, vec!["/quit"]);
    let s: Vec<&str> = slash_matches("s").iter().map(|c| c.slash).collect();
    assert_eq!(s[0], "/sessions");
    assert_eq!(s[1], "/settings");

    let mut state = new_state(Screen::Session);
    type_text(&mut state, "/mod");
    let only_models = render_text(&mut state, 120, 40);
    assert!(only_models.contains("/models"));
    assert!(!only_models.contains("/sessions"));
    press(&mut state, KeyCode::Char(' '));
    let closed = render_text(&mut state, 120, 40);
    assert!(!closed.contains("1 of 1"));
}

#[test]
fn enter_runs_tab_completes_and_esc_closes_keeping_text() {
    let mut state = new_state(Screen::Session);
    type_text(&mut state, "/mod");
    press(&mut state, KeyCode::Tab);
    assert_eq!(state.view.input, "/models");
    assert_eq!(state.view.input_cursor, "/models".chars().count());
    press(&mut state, KeyCode::Esc);
    assert!(state.view.slash_closed);
    assert_eq!(state.view.input, "/models");
    let text = render_text(&mut state, 120, 40);
    assert!(!text.contains("1 of 1"));
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.last_command, Some(ez_tui::commands::CommandId::Models));
    assert!(state.view.input.is_empty());
}

#[test]
fn a_line_that_names_no_command_stays_in_the_prompt() {
    let sent = |line: &str| {
        let mut state = new_state(Screen::Session);
        state.view.skills = Some(vec![("/release".to_owned(), "Ship.".to_owned())]);
        state.toast = Some(("there is no command /modles".to_owned(), None, true));
        type_text(&mut state, line);
        press(&mut state, KeyCode::Enter);
        let sent = state.pending_actions.drain(..).find_map(|action| match action {
            UiAction::Session(_, SessionAction::Prompt(text)) => Some(text),
            _ => None,
        });
        assert_eq!(state.view.input.is_empty(), sent.is_some(), "{line}");
        (sent, state.toast.map(|toast| toast.0))
    };
    let refused = |why: &str| (None, Some(why.to_owned()));
    assert_eq!(sent("/xyzzy"), refused("there is no command /xyzzy"));
    assert_eq!(sent("/xyzzy now"), refused("there is no command /xyzzy"));
    assert_eq!(sent("/models sonnet"), refused("/models takes no text after it"));
    for line in [
        "/release 1.2",
        "/usr/bin is empty",
        "/ is the root",
        " /xyzzy",
        " /models",
    ] {
        assert_eq!(sent(line), (Some(line.trim().to_owned()), None), "{line}");
    }
}

#[test]
fn clicking_a_command_row_runs_it() {
    let mut state = new_state(Screen::Session);
    type_text(&mut state, "/set");
    render_text(&mut state, 120, 40);
    click(&mut state, "slash:/settings");
    assert_eq!(state.last_command, Some(ez_tui::commands::CommandId::Settings));
    assert_eq!(state.screen, Screen::Settings);
    assert!(state.view.input.is_empty());
}

#[test]
fn help_opens_from_question_mark_and_the_bar_and_has_commands_and_keys() {
    let mut state = new_state(Screen::Session);
    press(&mut state, KeyCode::Char('?'));
    assert_eq!(state.screen, Screen::Help);
    let help = render_text(&mut state, 120, 100);
    for needle in [
        "/rewind",
        "send",
        "new line",
        "earlier prompts",
        "complete",
        "stop",
        "go to the next mode",
        "esc esc",
        "shell command",
    ] {
        assert!(help.contains(needle), "missing {needle}: {help}");
    }
    type_text(&mut state, "xyzzy");
    let empty = render_text(&mut state, 120, 40);
    assert!(empty.contains("Nothing fits."), "{empty}");
    for target in ["key:keys", "key:palette"] {
        let mut state = new_state(Screen::Session);
        render_text(&mut state, 120, 40);
        click(&mut state, target);
        assert_eq!(state.screen, Screen::Help, "{target}");
    }
}

fn snapshot(name: &str, state: &mut AppState, w: u16, h: u16) {
    let dir = format!("{}/tests/snapshots", env!("CARGO_MANIFEST_DIR"));
    let _ = std::fs::create_dir_all(&dir);
    let text = render_text(state, w, h);
    let path = format!("{dir}/{name}.txt");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() || !std::path::Path::new(&path).exists() {
        let _ = std::fs::write(&path, format!("{text}\n"));
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text, expected.trim_end_matches('\n'), "{name}");
}

#[test]
fn command_list_and_help_snapshots() {
    for (w, h, suffix) in [(80_u16, 24_u16, "80x24"), (120, 40, "120x40")] {
        let mut list_state = new_state(Screen::Session);
        type_text(&mut list_state, "/");
        snapshot(&format!("command_list_{suffix}_void"), &mut list_state, w, h);
        let mut help = new_state(Screen::Help);
        snapshot(&format!("help_{suffix}_void"), &mut help, w, h);
    }
}

#[test]
fn every_key_in_the_registry_runs_its_command() {
    for spec in COMMANDS {
        let (modifiers, letter) = match (spec.key.strip_prefix("alt+"), spec.key.strip_prefix('^')) {
            (Some(letter), _) => (KeyModifiers::ALT, letter),
            (None, Some(letter)) => (KeyModifiers::CONTROL, letter),
            (None, None) => continue,
        };
        let mut letters = letter.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            continue;
        };
        let mut state = new_state(Screen::Session);
        handle_key(&mut state, KeyEvent::new(KeyCode::Char(letter), modifiers));
        assert_eq!(state.last_command, Some(spec.id), "{} on {}", spec.label, spec.key);
    }
}

#[test]
fn skills_join_the_list_after_commands_and_are_sent_as_a_message() {
    let row = |name: &str, note: &str| (name.to_owned(), note.to_owned());
    let mut state = new_state(Screen::Session);
    state.skills = vec![
        row("/release", "Ship a version."),
        row("/models", "Hidden by the command."),
    ];
    type_text(&mut state, "/rel");
    let text = render_text(&mut state, 120, 40);
    assert!(text.contains("/release") && text.contains("Ship a version."), "{text}");
    press(&mut state, KeyCode::Tab);
    assert_eq!(state.view.input, "/release ", "there is room for a word more");
    type_text(&mut state, "1.2");
    press(&mut state, KeyCode::Enter);
    let sent = |text: &str| {
        let prompt = ez_protocol::SessionAction::Prompt(text.to_owned());
        ez_protocol::UiAction::Session(String::new(), prompt)
    };
    let last = |state: &ez_tui::AppState| match state.pending_actions.last() {
        Some(ez_protocol::UiAction::Session(_, action)) => {
            Some(ez_protocol::UiAction::Session(String::new(), action.clone()))
        }
        _ => None,
    };
    assert_eq!(last(&state), Some(sent("/release 1.2")));
    // The session's own skills count once it is there.
    let mut state = new_state(Screen::Session);
    state.skills = vec![row("/release", "Ship a version.")];
    state.view.skills = Some(vec![row("/deploy", "Put it online.")]);
    type_text(&mut state, "/dep");
    press(&mut state, KeyCode::Enter);
    assert_eq!(last(&state), Some(sent("/deploy")));
    type_text(&mut state, "/rel");
    assert!(!render_text(&mut state, 120, 40).contains("Ship a version."));
}
