//! The numbers under the prompt are true or absent.

use std::sync::Arc;

use ez_protocol::{Event, ModelEntry, ModelId, TokenUsage};
use ez_tui::screens::recap::format_exit_recap;
use ez_tui::store::{AppState, Screen};

mod frame;

fn session(provider: &str, model: &str) -> AppState {
    let model = ModelId {
        provider: provider.to_owned(),
        id: model.to_owned(),
    };
    let mut state = AppState::new(Screen::Session, "~/checkout", model);
    state.view.id = "s-1".to_owned();
    state.apply_event(Event::MessageUser {
        session_id: "s-1".to_owned(),
        message_id: "m-1".to_owned(),
        text: "add billing webhooks".to_owned(),
        images: Vec::new(),
    });
    state
}

fn own(context_window: u64) -> ModelEntry {
    ModelEntry {
        provider: "acme".to_owned(),
        id: "secret-1".to_owned(),
        label: "Secret".to_owned(),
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
        thinks: ez_protocol::Thinks::default(),
        released: None,
    }
}

fn replied(state: &mut AppState, new: u64, cached: u64, written: u64) {
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-2".to_owned(),
        usage: TokenUsage {
            input_tokens: new,
            output_tokens: written,
            cache_read_tokens: cached,
            cache_write_tokens: 0,
        },
        truncated: false,
        model: None,
    });
}

fn bar(state: &mut AppState, width: u16) -> String {
    frame::rows(state, width, 40).pop().unwrap_or_default()
}

#[test]
fn nothing_is_claimed_before_the_first_reply_or_about_an_unknown_model() {
    let mut state = session("acme", "secret-1");
    let before = bar(&mut state, 120);
    assert!(!before.contains('%') && !before.contains('$'), "{before}");
    replied(&mut state, 1_000, 3_000, 200);
    let after = bar(&mut state, 120);
    assert!(after.contains("4.2k   75% cache"), "{after}");
    assert!(!after.contains('$') && !after.contains("━"), "{after}");

    state.own_model = Some(own(42_000));
    state.keep_own_model();
    let known = bar(&mut state, 120);
    assert!(known.contains("10% 4.2k   75% cache"), "{known}");
}

/// Puts the model of `session("anthropic", ..)` in the list, which starts empty.
fn list_the_model(state: &mut AppState) {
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
        thinks: ez_protocol::Thinks::default(),
        released: None,
    }]);
}

#[test]
fn context_is_the_last_reply_and_cost_is_all_of_them() {
    let mut state = session("anthropic", "claude-sonnet-5-5");
    list_the_model(&mut state);
    replied(&mut state, 1_000, 0, 1_000);
    let first = state.view.cost_usd;
    replied(&mut state, 100, 2_000, 100);
    assert_eq!(state.view.context_tokens, 2_200);
    assert!(first > 0.0 && state.view.cost_usd > first);
    for (width, parts) in [
        (120, vec!["▆", "2.2k", " cache", "$", "commands"]),
        (80, vec!["%", "$", "?"]),
    ] {
        let bar = bar(&mut state, width);
        assert!(parts.iter().all(|part| bar.contains(part)), "{width}: {bar}");
    }
}

#[test]
fn after_compacting_the_context_shows_the_summary_until_the_next_reply() {
    let mut state = session("anthropic", "claude-sonnet-5-5");
    list_the_model(&mut state);
    replied(&mut state, 900_000, 0, 1_000);
    let summary = "We counted.";
    state.apply_event(Event::SessionCompacted {
        session_id: "s-1".to_owned(),
        summary: summary.to_owned(),
        kept: 0,
        prompt: None,
        prompt_images: Vec::new(),
    });
    let tokens = (summary.len() as u64).div_ceil(4);
    assert_eq!(
        (state.view.context_summary_tokens, state.view.context_tokens),
        (tokens, tokens)
    );
    assert!(state.context_share().is_some());
    replied(&mut state, 10_000, 0, 0);
    assert_eq!(state.view.context_tokens, 10_000);
}

#[test]
fn the_context_screen_shows_what_fills_it() {
    let mut state = session("anthropic", "claude-sonnet-5-5");
    replied(&mut state, 9_000, 3_000, 200);
    state.screen = Screen::Usage;
    let text = frame::rows(&mut state, 120, 40).join("\n");
    assert!(
        text.contains("instructions") && text.contains("in use") && text.contains("12.2k"),
        "{text}"
    );
    assert!(text.contains("you") && text.contains("1 message"), "{text}");
}

#[test]
fn the_recap_says_how_to_go_on_and_is_silent_when_nothing_happened() {
    let mut state = session("fake", "scripted");
    assert!(format_exit_recap(&state).contains("ez --resume s-1"));
    state.new_session();
    assert_eq!(format_exit_recap(&state), "");
}

#[test]
fn a_reply_counts_with_the_price_of_the_model_that_wrote_it() {
    let mut state = session("acme", "secret-1");
    let priced = ModelEntry {
        id: "swift-9".to_owned(),
        input_per_million: Some(1.0),
        output_per_million: Some(5.0),
        ..own(8_000)
    };
    let known = priced.model_id();
    Arc::make_mut(&mut state.catalog.entries).insert(known.to_string(), priced);
    state.apply_event(Event::ModelSteppedIn {
        session_id: "s-1".to_owned(),
        model: known.clone(),
        instead_of: state.view.model.clone(),
        reason: "acme is overloaded".to_owned(),
    });
    state.apply_event(Event::MessageDone {
        session_id: "s-1".to_owned(),
        message_id: "m-2".to_owned(),
        usage: TokenUsage {
            input_tokens: 1_000,
            output_tokens: 200,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
        },
        truncated: false,
        model: Some(known),
    });
    assert_eq!(state.view.cost(), Some(0.002));
    let screen = frame::rows(&mut state, 120, 40).join("\n");
    assert!(
        screen.contains("acme is overloaded · acme/swift-9 steps in"),
        "{screen}"
    );
}
