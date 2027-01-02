//! The model list: the models of every connected provider, then every other provider.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ez_protocol::{Event, ModelEntry, ModelId, Setting, UiAction};
use ez_tui::commands::CommandId;
use ez_tui::input::{handle_key, handle_mouse};
use ez_tui::store::{AppState, Screen};
use providers::{connected, entry, fresh, press, ready, takes_the_key, write};

mod frame;
mod providers;
mod shots;

fn text(state: &mut AppState) -> String {
    frame::rows(state, 120, 36).join("\n")
}

fn in_use(id: &str) -> AppState {
    let mut state = connected(Screen::Home);
    state.view.model = entry("opencode-go", id).model_id();
    state
}

#[test]
fn one_list_has_every_model_that_can_be_used_and_every_provider_to_connect() {
    let mut state = in_use("deepseek-v4.1-flash");
    (state.now_unix, state.catalog.checked_at) = (1_000_120, Some(1_000_000));
    state.open_models();
    assert_eq!(state.pending_actions, [UiAction::RerunDoctor]);
    for (width, height) in [(120, 36), (80, 24)] {
        shots::snapshot_screen("models", &mut state, width, height);
    }
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Tab);
    press(&mut state, KeyCode::Tab);
    let next = text(&mut state);
    assert!(next.contains("› ○ Anthropic"), "tab goes from part to part: {next}");
    press(&mut state, KeyCode::End);
    let end = text(&mut state);
    assert!(end.contains("change a key") && end.contains("› ✓ OpenDesign"), "{end}");
    write(&mut state, "deepseek flash");
    shots::snapshot_screen("models_search", &mut state, 120, 36);
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.screen, state.query.as_str()), (Screen::Models, ""));
    press(&mut state, KeyCode::Esc);
    assert_eq!(state.screen, Screen::Home);
}

#[test]
fn only_connected_providers_are_searched_and_the_newest_model_comes_first() {
    let mut state = connected(Screen::Home);
    state.catalog.merge(vec![entry("mistral", "deepseek-copy")]);
    state.open_models();
    write(&mut state, "deepseek");
    let shown = text(&mut state);
    assert!(
        shown.contains("5 models") && !shown.contains("deepseek-copy"),
        "{shown}"
    );
    press(&mut state, KeyCode::Esc);
    let newest = ModelEntry {
        released: Some("2027-01-01".to_owned()),
        ..entry("opencode-go", "zz-new")
    };
    state.catalog.merge(vec![newest]);
    state.open_models();
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "zz-new");
}

#[test]
fn a_provider_without_a_key_asks_for_it_in_the_list_and_then_offers_its_models() {
    let mut state = in_use("glm-5.4");
    state.catalog.merge(vec![entry("anthropic", "claude-haiku-5-5")]);
    state.open_models();
    write(&mut state, "anthropic");
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.connect.is_some()), (Screen::Models, true));
    press(&mut state, KeyCode::Esc);
    assert_eq!((state.screen, state.connect.is_some()), (Screen::Models, false));
    press(&mut state, KeyCode::Enter);
    write(&mut state, "k1");
    press(&mut state, KeyCode::Enter);
    takes_the_key(&mut state);
    let shown = text(&mut state);
    assert!(shown.contains("›   claude-haiku-5-5"), "{shown}");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "claude-haiku-5-5");
}

#[test]
fn login_opens_the_list_at_the_first_provider_without_a_key() {
    let mut state = connected(Screen::Home);
    state.run_command(CommandId::Login);
    assert_eq!(state.screen, Screen::Models);
    let shown = text(&mut state);
    assert!(shown.contains("› ○ Anthropic"), "{shown}");
}

#[test]
fn a_model_that_is_not_listed_can_be_used_as_written() {
    let mut state = fresh(Screen::Session);
    state.open_models();
    write(&mut state, "openrouter/maker/custom-1");
    let shown = text(&mut state);
    assert!(
        shown.contains("0 models") && shown.contains("maker/custom-1"),
        "{shown}"
    );
    assert!(shown.contains("use as written"), "{shown}");
    press(&mut state, KeyCode::Enter);
    let picked = ModelId {
        provider: "openrouter".to_owned(),
        id: "maker/custom-1".to_owned(),
    };
    assert_eq!(state.view.model, picked);
    let saved = UiAction::Save(vec![Setting::Model(picked)]);
    assert!(state.pending_actions.contains(&saved));

    // Nobody knows the models of this one, so a name alone is enough.
    let mut state = fresh(Screen::Home);
    state.doctor_rows = vec![ready("lab-1", "configured")];
    state.open_models();
    write(&mut state, "brand-new-7");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, entry("lab-1", "brand-new-7").model_id());
}

#[test]
fn a_whole_name_picks_that_model_and_not_the_first_that_contains_it() {
    let mut state = fresh(Screen::Session);
    state.catalog.merge(vec![
        entry("a-openai", "gpt-9"),
        entry("openai", "gpt-9"),
        entry("openai", "gpt-9-mini"),
    ]);
    state.doctor_rows = vec![ready("a-openai", "configured"), ready("openai", "configured")];
    state.open_models();
    write(&mut state, "openai/gpt-9");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, entry("openai", "gpt-9").model_id());
}

#[test]
fn with_nothing_connected_the_picker_offers_to_connect() {
    let mut state = fresh(Screen::Home);
    state
        .catalog
        .merge((0..500).map(|n| entry("mistral", &format!("m-{n}"))).collect());
    state.open_models();
    let shown = text(&mut state);
    assert!(
        shown.contains("0 connected") && shown.contains("› ○ Anthropic"),
        "{shown}"
    );
    assert!(!shown.contains("m-1"), "no model is listed that cannot answer: {shown}");
    write(&mut state, "xyz");
    let shown = text(&mut state);
    assert!(shown.contains("Nothing fits. Write provider/model"), "{shown}");
}

#[test]
fn picking_a_model_goes_back_to_where_the_picker_was_opened() {
    let mut state = in_use("glm-5.4");
    state.open_models();
    press(&mut state, KeyCode::Down);
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.view.model.id.as_str()), (Screen::Home, "grok-4.7"));
    // The model in use, picked again, closes the list the same way.
    state.open_models();
    press(&mut state, KeyCode::Enter);
    assert_eq!((state.screen, state.view.model.id.as_str()), (Screen::Home, "grok-4.7"));

    write(&mut state, "add billing webhooks");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Session, "a message sent is what opens a session");
}

#[test]
fn a_model_picked_for_a_waiting_message_leaves_it_on_home() {
    let mut state = connected(Screen::Home);
    write(&mut state, "add billing webhooks");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.screen, Screen::Models);
    press(&mut state, KeyCode::Enter);
    assert_eq!(
        (state.screen, state.view.input.as_str()),
        (Screen::Home, "add billing webhooks")
    );
}

#[test]
fn a_switch_before_the_first_message_is_no_part_of_the_conversation() {
    let mut state = fresh(Screen::Session);
    let id = state.view.id.clone();
    let switched = |model: &str| Event::ModelSwitched {
        session_id: id.clone(),
        model: entry("acme", model).model_id(),
    };
    state.apply_event(switched("swift-9"));
    assert!(state.view.transcript.is_empty());
    assert_eq!(state.view.model.id, "swift-9");
    state.apply_event(Event::MessageUser {
        session_id: id.clone(),
        message_id: "m-1".to_owned(),
        text: "hello".to_owned(),
        images: Vec::new(),
    });
    state.apply_event(switched("swift-8"));
    assert_eq!(state.view.transcript.len(), 2);
}

#[test]
fn a_new_list_does_not_move_the_pick_to_another_model() {
    let mut state = fresh(Screen::Home);
    state.doctor_rows = vec![ready("acme", "configured")];
    state.catalog.merge(vec![entry("acme", "m2"), entry("acme", "m4")]);
    state.open_models();
    press(&mut state, KeyCode::Down);
    let mut newer = state.catalog.clone();
    newer.merge(vec![entry("acme", "m1"), entry("acme", "m3")]);
    state.take_models(newer);
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.id, "m4");
}

#[test]
fn a_long_list_scrolls_with_the_wheel_and_rows_take_two_clicks() {
    let mut state = fresh(Screen::Home);
    state.doctor_rows = vec![ready("acme", "configured")];
    state
        .catalog
        .merge((0..200).map(|n| entry("acme", &format!("m{n:03}"))).collect());
    state.open_models();
    let wheel = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    let _ = text(&mut state);
    while state.selected < 199 {
        handle_mouse(&mut state, wheel(MouseEventKind::ScrollDown, 60, 18));
    }
    let end = text(&mut state);
    assert!(end.contains("m199"), "{end}");
    let row = state
        .hits
        .iter()
        .find(|hit| hit.target == "models:row:196")
        .map(|hit| hit.rect);
    let row = row.unwrap_or_default();
    let click = wheel(
        MouseEventKind::Down(crossterm::event::MouseButton::Left),
        row.x + 3,
        row.y,
    );
    handle_mouse(&mut state, click);
    assert_eq!((state.selected, state.screen), (196, Screen::Models));
    let picked = text(&mut state);
    assert!(picked.contains("m199"), "the list stays where it is: {picked}");
    handle_mouse(&mut state, click);
    assert_eq!(state.view.model.id, "m196");
}

#[test]
fn a_provider_stands_in_the_list_once_and_is_found_by_what_it_is_known_for() {
    let mut state = in_use("deepseek-v4.1-flash");
    state.open_models();
    write(&mut state, "gemini");
    let found = text(&mut state);
    assert_eq!(found.matches("○ Google").count(), 1, "{found}");
}

#[test]
fn ctrl_r_refreshes_models_and_ctrl_l_starts_openai_oauth_in_tui() {
    let mut state = in_use("deepseek-v4.1-flash");
    state.open_models();
    state.pending_actions.clear();
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert!(state.pending_actions.contains(&UiAction::RefreshModels));
    assert!(state.pending_actions.contains(&UiAction::RerunDoctor));

    write(&mut state, "openai");
    let shown = text(&mut state);
    assert!(shown.contains("ChatGPT sign-in"), "{shown}");
    state.pending_actions.clear();
    handle_key(&mut state, KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL));
    assert!(state.pending_actions.contains(&UiAction::OAuthLogin {
        provider: "openai".to_owned(),
    }));
}

#[test]
fn builtin_providers_sort_first_empty_catalog_providers_hide_and_search_counts_providers() {
    let mut state = fresh(Screen::Home);
    providers::add_provider(&mut state.catalog, providers::provider("302ai", "302.AI"));
    providers::add_provider(&mut state.catalog, providers::provider("abacus", "Abacus"));
    providers::add_provider(
        &mut state.catalog,
        providers::provider("dead-provider", "Dead Provider"),
    );
    state
        .catalog
        .merge(vec![entry("302ai", "m1"), entry("abacus", "m2"), entry("vercel", "v1")]);
    state.catalog.is_listed = true;
    state.open_models();
    let shown = text(&mut state);
    assert!(
        !shown.contains("Dead Provider") && !shown.contains("Perplexity"),
        "0-model listed catalog providers should not clutter the picker: {shown}"
    );
    let vercel_pos = shown.find("Vercel AI Gateway");
    let third_party_pos = shown.find("302.AI");
    assert!(
        vercel_pos.is_some() && third_party_pos.is_none_or(|p| vercel_pos < Some(p)),
        "built-in Vercel AI Gateway should appear ahead of third-party 302.AI: {shown}"
    );
    write(&mut state, "vercel");
    let filtered = text(&mut state);
    assert!(
        filtered.contains("Vercel AI Gateway") && filtered.contains("1 model"),
        "{filtered}"
    );
}
