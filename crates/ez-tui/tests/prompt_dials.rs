//! The effort level and the provider in the prompt, on every page with one.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ez_core::question;
use ez_protocol::{
    BarStyle, Effort, MemberState, ModelEntry, ModelId, PendingApproval, SavedSession, Setting, Thinks, UiAction,
};
use ez_tui::input::handle_mouse;
use ez_tui::store::{AppState, Screen, TranscriptItem};
use serde_json::Value;

mod frame;
mod providers;

const ALL: &str = "Build · Claude Sonnet 5.5 · high · Anthropic";

/// A model that knows the levels low and high, while medium is set.
fn state(screen: Screen) -> AppState {
    let model = ModelId {
        provider: "anthropic".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    let mut state = AppState::new(screen, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    providers::add_provider(&mut state.catalog, providers::provider("anthropic", "Anthropic"));
    thinks(&mut state, &[Effort::Low, Effort::High], false, false);
    state
}

fn thinks(state: &mut AppState, levels: &[Effort], can_stop: bool, budget: bool) {
    state.catalog.merge(vec![ModelEntry {
        label: "Claude Sonnet 5.5".to_owned(),
        thinks: Thinks {
            levels: levels.to_vec(),
            can_stop,
            budget,
        },
        ..providers::entry("anthropic", "claude-sonnet-5-5")
    }]);
}

/// The bottom inner footer row of the prompt slab.
fn edge(state: &mut AppState, width: u16) -> String {
    let rows = frame::rows(state, width, 30);
    let mode_y = state
        .hits
        .iter()
        .rev()
        .find(|hit| hit.target == "bar:mode")
        .map(|hit| usize::from(hit.rect.y));
    mode_y.and_then(|y| rows.get(y)).cloned().unwrap_or_default()
}

fn running(state: &mut AppState) {
    state.view.member_state = MemberState::Thinking;
    state.view.input = "add a test".to_owned();
    state.view.input_cursor = state.view.input.len();
}

#[test]
fn every_page_with_a_prompt_names_the_effort_and_the_provider() {
    let mut home = state(Screen::Home);
    home.sessions = vec![SavedSession {
        id: "s-9".to_owned(),
        title: "billing webhooks".to_owned(),
        folder: "/work/checkout".to_owned(),
        model: "fake/scripted".to_owned(),
        turns: 1,
        active_at: 0,
    }];
    let mut session = state(Screen::Session);
    session.view.transcript.push(TranscriptItem::note("ready"));
    let mut asking = state(Screen::Session);
    asking.view.pending_approval = Some(PendingApproval {
        number: 1,
        question: question("shell", "npm test", &Value::Null, false),
        open: false,
    });
    let pages = [
        ("first home", state(Screen::Home)),
        ("home", home),
        ("new session", state(Screen::Session)),
        ("session", session),
        ("question", asking),
    ];
    for (name, mut page) in pages {
        for width in [80, 120, 160] {
            let edge = edge(&mut page, width);
            assert!(edge.contains(ALL), "{name} at {width}: {edge}");
        }
    }
}

#[test]
fn the_effort_is_what_the_model_is_asked_for() {
    use Effort::{High, Low, Medium, Off};
    let cases: [(&[Effort], bool, bool, Effort, &str); 8] = [
        (&[Low, High], false, false, Medium, " · high · "),
        (&[Low, High], false, false, Off, " · low · "),
        (&[Low, High], true, false, Off, " · no thinking · "),
        (&[], false, true, High, " · high · "),
        (&[], false, true, Off, " · low · "),
        (&[], true, false, Medium, " · thinking · "),
        (&[], true, false, Off, " · no thinking · "),
        (&[], false, false, Medium, "Sonnet 5.5 · Anthropic"),
    ];
    for (levels, can_stop, budget, effort, shown) in cases {
        let mut state = state(Screen::Session);
        thinks(&mut state, levels, can_stop, budget);
        state.effort = effort;
        let edge = edge(&mut state, 120);
        assert!(
            edge.contains(shown),
            "{levels:?} {can_stop} {budget} {effort:?}: {edge}"
        );
    }
}

#[test]
fn the_effort_follows_the_model_and_the_list() {
    let mut state = state(Screen::Session);
    assert!(edge(&mut state, 120).contains(" · high · "));
    thinks(&mut state, &[Effort::Medium], false, false);
    assert!(edge(&mut state, 120).contains(" · medium · "));
    state.view.model.id = "claude-0".to_owned();
    assert!(edge(&mut state, 120).contains("claude-0 · Anthropic"));
    // A server of one's own often has a model of the list, under the same name.
    state.view.model = ModelId {
        provider: "my-server".to_owned(),
        id: "claude-sonnet-5-5".to_owned(),
    };
    assert!(edge(&mut state, 120).contains(" · medium · my-server"));
}

#[test]
fn without_a_model_there_is_no_provider_and_no_effort() {
    let edge = edge(&mut providers::fresh(Screen::Home), 120);
    assert!(edge.contains("Build · no model yet"), "{edge}");
    assert!(!edge.contains("Anthropic") && !edge.contains("high"), "{edge}");
}

#[test]
fn a_click_changes_the_effort_or_opens_the_models() {
    let mut state = state(Screen::Session);
    click(&mut state, "bar:effort");
    assert_eq!(state.effort, Effort::High);
    assert_eq!(
        state.pending_actions,
        [UiAction::Save(vec![Setting::Effort(Effort::High)])]
    );
    click(&mut state, "bar:provider");
    assert_eq!(state.screen, Screen::Models);
}

fn click(state: &mut AppState, target: &str) {
    frame::rows(state, 120, 30);
    let spot = state.hits.iter().rev().find(|hit| hit.target == target);
    let spot = spot.map(|hit| hit.rect).unwrap_or_default();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: spot.x + 1,
        row: spot.y,
        modifiers: KeyModifiers::NONE,
    };
    handle_mouse(state, event);
}

#[test]
fn a_narrow_prompt_leaves_out_whole_words_and_keeps_the_send_buttons() {
    let mut state = state(Screen::Session);
    running(&mut state);
    let mut shown = Vec::new();
    for width in 66..=140 {
        let edge = edge(&mut state, width);
        assert!(edge.contains("  ⏎ queue   steer  steer now"), "{width}: {edge}");
        let dials = edge.split("  ⏎").next().unwrap_or_default();
        shown.push(dials.trim().to_owned());
    }
    shown.dedup();
    let steps = ["Build · Claude Sonnet 5.5", "Build · Claude Sonnet 5.5 · high", ALL];
    assert_eq!(shown, steps);
}

#[test]
fn the_count_of_hidden_lines_stays_free() {
    let mut state = state(Screen::Session);
    state.view.input = "line\n".repeat(40);
    for width in 40..=120 {
        let edge = edge(&mut state, width);
        assert!(edge.contains(" more"), "{width}: {edge}");
    }
}

#[test]
fn the_other_bar_styles_show_both_and_keep_the_numbers() {
    for style in [BarStyle::Chips, BarStyle::Mode, BarStyle::Words, BarStyle::Labels] {
        let mut state = state(Screen::Session);
        state.styles.bar = style;
        for width in [40, 60, 80, 120] {
            let bar = frame::rows(&mut state, width, 30).pop().unwrap_or_default();
            assert!(bar.contains('?'), "{style:?} at {width}: {bar}");
            let both = bar.contains("high") && bar.contains("Anthropic");
            assert!(both || width < 80, "{style:?} at {width}: {bar}");
        }
    }
}
