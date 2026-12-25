//! Help, Usage, Doctor, Loaders and overlay navigation fixes.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ez_core::Look;
use ez_protocol::{ModelId, TokenUsage};
use ez_tui::commands::{COMMANDS, CommandId, filter_commands};
use ez_tui::input::handle_key;
use ez_tui::store::{AppState, SavedSession, Screen, TranscriptItem, UiAction};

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
fn help_commands_show_their_key_and_fit_at_120_and_scroll_at_80() {
    let mut state = session();
    state.screen = Screen::Keys;
    state.tab = 0;
    let wide = text(&mut state, 120, 40);
    for spec in COMMANDS {
        let name = if spec.slash.is_empty() { spec.label } else { spec.slash };
        assert!(wide.contains(name), "missing {name}");
        assert!(wide.contains(spec.key), "missing key {} for {name}", spec.key);
        assert!(wide.contains(spec.description), "missing description for {name}");
    }
    assert_eq!(
        filter_commands("alt+right").iter().map(|c| c.id).collect::<Vec<_>>(),
        [CommandId::NextTab]
    );
    assert!(
        filter_commands("alt+left")
            .iter()
            .any(|c| c.id == CommandId::PreviousTab)
    );
    assert!(filter_commands("alt+w").iter().any(|c| c.id == CommandId::CloseTab));

    state.screen = Screen::Keys;
    state.tab = 0;
    state.query.clear();
    let narrow = text(&mut state, 80, 24);
    assert!(narrow.contains("alt+right") && narrow.contains("next tab"), "{narrow}");
    assert!(narrow.contains("more"), "{narrow}");
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 24);
    assert!(end.contains("/quit") && end.contains("above"), "{end}");
    press(&mut state, KeyCode::Home);
    assert_eq!(state.page_scroll, 0);
    state.page_scroll = 5;
    state.query.clear();
    for ch in "xyzzy".chars() {
        press(&mut state, KeyCode::Char(ch));
    }
    assert_eq!(state.page_scroll, 0, "typing a search starts at the top");
}

#[test]
fn help_shortcuts_cover_the_keys_and_scroll_at_80() {
    let mut state = session();
    state.screen = Screen::Keys;
    state.tab = 1;
    let wide = text(&mut state, 120, 40);
    for needle in [
        "send",
        "new line",
        "earlier prompts",
        "complete a command",
        "stop",
        "next mode: Ask, Build",
        "esc esc",
        "command palette",
        "new session",
        "find in session",
        "previous tab",
        "next tab",
        "close tab",
        "left panel",
        "right panel",
        "thinking effort",
        "loader gallery",
        "doctor",
        "setup",
        "shell command",
        "queue actions",
    ] {
        assert!(wide.contains(needle), "missing {needle}: {wide}");
    }
    state.tab = 1;
    state.page_scroll = 0;
    let narrow = text(&mut state, 80, 24);
    assert!(narrow.contains("earlier prompts"), "{narrow}");
    assert!(!narrow.contains("shell command"), "{narrow}");
    press(&mut state, KeyCode::PageDown);
    assert!(state.page_scroll > 0);
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 24);
    assert!(
        end.contains("shell command") && end.contains("clear, stop, or twice"),
        "{end}"
    );
    assert!(end.contains("above"), "{end}");
    press(&mut state, KeyCode::Tab);
    assert_eq!(state.page_scroll, 0);
    assert_eq!(state.tab % 2, 0);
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
            duration_ms: 4_100,
            usage,
            cost_micros: 20_000,
            context_tokens: 12_700,
            unpriced: false,
        },
    ];
    state
}

#[test]
fn usage_reaches_every_section_at_80x24_and_keeps_wide_layout() {
    let mut state = usage_state();
    let top = text(&mut state, 80, 24);
    for tile in ["spent", "tokens", "cache", "time"] {
        assert!(top.contains(tile), "missing {tile}: {top}");
    }
    assert!(top.contains("more"), "{top}");
    press(&mut state, KeyCode::PageDown);
    let mid = text(&mut state, 80, 24);
    assert!(
        mid.contains("tokens by turn") || mid.contains("what they were"),
        "{mid}"
    );
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 24);
    assert!(end.contains("prices") && end.contains("turn by turn"), "{end}");
    assert!(end.contains("above"), "{end}");
    press(&mut state, KeyCode::Home);
    assert_eq!(state.page_scroll, 0);

    let wide = text(&mut state, 120, 40);
    for needle in [
        "spent",
        "tokens",
        "cache",
        "time",
        "tokens by turn",
        "turn by turn",
        "what they were",
        "prices",
    ] {
        assert!(wide.contains(needle), "wide missing {needle}: {wide}");
    }
}

fn doctor_state() -> AppState {
    let mut state = session();
    state.screen = Screen::Doctor;
    let check = |group: &str, name: &str, status: &'static str, detail: &str| {
        (group.to_owned(), name.to_owned(), status, detail.to_owned())
    };
    state.doctor_rows = vec![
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
    ];
    state
}

#[test]
fn doctor_scrolls_to_providers_and_about_at_80x24() {
    let mut state = doctor_state();
    let top = text(&mut state, 80, 24);
    assert!(top.contains("terminal") && top.contains("run again"), "{top}");
    assert!(!top.contains("what this looks at"), "{top}");
    press(&mut state, KeyCode::End);
    let end = text(&mut state, 80, 24);
    assert!(end.contains("what this looks at"), "{end}");
    assert!(end.contains("Nothing leaves this computer"), "{end}");
    assert!(end.contains("above"), "{end}");
    assert!(state.page_scroll > 0);
    press(&mut state, KeyCode::Home);
    assert_eq!(state.page_scroll, 0);
    press(&mut state, KeyCode::Char('r'));
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);

    state.page_scroll = 0;
    let wide = text(&mut state, 120, 40);
    for needle in ["terminal", "setup", "models", "git", "what this looks at"] {
        assert!(wide.contains(needle), "wide missing {needle}: {wide}");
    }
}

#[test]
fn loaders_reach_bar_and_decode_with_arrows() {
    let mut state = session();
    state.screen = Screen::Loaders;
    state.selected = 0;
    let wide = text(&mut state, 120, 40);
    assert!(wide.contains("Torus") && wide.contains("Crew"), "{wide}");
    assert!(!wide.contains("Bar") && !wide.contains("Decode"), "{wide}");
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Down);
    assert_eq!(state.selected, 6);
    let reached = text(&mut state, 120, 40);
    assert!(reached.contains("Bar") && reached.contains("Decode"), "{reached}");
    press(&mut state, KeyCode::Left);
    assert_eq!(state.selected, 5);
    assert!(text(&mut state, 120, 40).contains("Braille"));
    press(&mut state, KeyCode::Right);
    assert_eq!(state.selected, 6);

    state.selected = 0;
    let narrow = text(&mut state, 80, 24);
    assert!(narrow.contains("Torus"), "{narrow}");
    for _ in 0..3 {
        press(&mut state, KeyCode::Down);
    }
    assert_eq!(state.selected, 6);
    let reached = text(&mut state, 80, 24);
    assert!(reached.contains("Bar") && reached.contains("Decode"), "{reached}");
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
        CommandId::Keys,
        CommandId::Sessions,
        CommandId::Usage,
        CommandId::Doctor,
        CommandId::Palette,
    ] {
        let mut state = session();
        state.screen = Screen::Home;
        state.sessions = vec![saved("s-2", "from home")];
        state.view.transcript = vec![TranscriptItem::note("session transcript body")];
        state.run_command(command);
        assert!(state.return_screen == Some(Screen::Home), "{command:?}");
        if command == CommandId::Keys {
            let open = text(&mut state, 120, 40);
            assert!(!open.lines().next().unwrap_or_default().contains('◧'), "{open}");
            assert!(!open.contains("session transcript body"), "{open}");
        }
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.screen, Screen::Home, "esc from {command:?}");
        assert_eq!(state.return_screen, None);
    }
    let mut state = session();
    state.screen = Screen::Home;
    state.sessions = vec![saved("s-2", "from home")];
    state.run_command(CommandId::Keys);
    handle_key(&mut state, KeyEvent::from(KeyCode::Esc));
    assert_eq!(state.screen, Screen::Home);

    let mut state = session();
    state.view.transcript = vec![TranscriptItem::note("session transcript body")];
    state.run_command(CommandId::Keys);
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
    assert!(empty.contains("ask for anything"), "{empty}");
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
fn monochrome_bars_have_a_distinct_track() {
    let mut state = usage_state();
    state.look = Look::Mono;
    state.screen = Screen::Context;
    let context = text(&mut state, 120, 40);
    assert!(context.contains('░') && context.contains('█'), "{context}");
    state.screen = Screen::Usage;
    let usage = text(&mut state, 120, 40);
    assert!(usage.contains('·') && usage.contains('━'), "{usage}");
}

#[test]
fn sessions_empty_search_explains_it_in_the_detail_pane() {
    let mut state = session();
    state.screen = Screen::Sessions;
    state.sessions = vec![saved("s-2", "billing webhooks")];
    state.query = "zzzz".to_owned();
    let screen = text(&mut state, 120, 40);
    assert!(screen.contains("No matching sessions."), "{screen}");
    assert!(screen.contains("Try a different search."), "{screen}");
}
