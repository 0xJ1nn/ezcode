//! The model picker: one list with a search field, at every width and look.

use crossterm::event::{KeyCode, KeyEvent};
use ez_core::{Look, Setting};
use ez_models::ModelEntry;
use ez_protocol::ModelId;
use ez_tui::input::handle_key;
use ez_tui::screens::render;
use ez_tui::store::{AppState, Screen, UiAction};
use ez_tui::theme::Palette;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

fn fresh() -> AppState {
    let none = ModelId {
        provider: String::new(),
        id: String::new(),
    };
    AppState::new(Screen::Session, "~/checkout", none)
}

fn entry(id: &str) -> ModelEntry {
    ModelEntry {
        provider: "acme".to_owned(),
        id: id.to_owned(),
        label: id.to_owned(),
        address: None,
        format: None,
        context_window: 1_000,
        input_per_million: Some(0.0),
        output_per_million: Some(0.0),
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

fn press(state: &mut AppState, code: KeyCode) {
    handle_key(state, KeyEvent::from(code));
}

fn write(state: &mut AppState, text: &str) {
    text.chars().for_each(|ch| press(state, KeyCode::Char(ch)));
}

fn picker_frame(state: &mut AppState, look: Look, width: u16, height: u16) -> (Vec<String>, Buffer) {
    state.look = look;
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render(&mut buf, area, state);
    let cell = |x, y| buf.cell((x, y)).map_or(" ", |cell| cell.symbol());
    let rows = (0..height).map(|y| (0..width).map(|x| cell(x, y)).collect()).collect();
    (rows, buf)
}

#[test]
fn the_picker_opens_on_the_current_model_and_lists_every_provider() {
    let mut state = fresh();
    let from = |provider: &str| ModelEntry {
        provider: provider.to_owned(),
        ..entry("swift-9")
    };
    state.catalog.merge(vec![from("cerebras"), from("xai")]);
    let current = from("cerebras").model_id();
    state.view.model = current.clone();
    state.open_models();
    assert_eq!(state.tab, 0);
    let found = state.models_found();
    let names: Vec<String> = found
        .iter()
        .map(|entry| format!("{}/{}", entry.provider, entry.id))
        .collect();
    assert!(names.windows(2).all(|pair| pair[0] <= pair[1]), "alphabetical");
    assert!(names.contains(&"cerebras/swift-9".to_owned()));
    assert!(names.contains(&"xai/swift-9".to_owned()));
    assert_eq!(found[state.selected].model_id(), current);
}

#[test]
fn a_typed_model_name_can_be_used_as_written() {
    let mut state = fresh();
    state.open_models();
    write(&mut state, "xai/custom-1");
    let rows = picker_frame(&mut state, Look::Void, 120, 40).0.join("\n");
    assert!(rows.contains("0 found"), "{rows}");
    assert!(rows.contains("xai/custom-1"), "{rows}");
    assert!(rows.contains("use as written"), "{rows}");
    press(&mut state, KeyCode::Enter);
    let picked = ModelId {
        provider: "xai".to_owned(),
        id: "custom-1".to_owned(),
    };
    assert_eq!(state.view.model, picked);
    assert!(
        state
            .pending_actions
            .contains(&UiAction::Save(vec![Setting::Model(picked)]))
    );
}

#[test]
fn a_name_with_a_slash_in_the_model_can_be_written() {
    let mut state = fresh();
    state.open_models();
    write(&mut state, "openrouter/maker/custom-1");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model.provider, "openrouter");
    assert_eq!(state.view.model.id, "maker/custom-1");
}

#[test]
fn searching_picks_the_name_written_or_the_first_found() {
    let mut state = fresh();
    let listed = |provider: &str, id: &str| ModelEntry {
        provider: provider.to_owned(),
        ..entry(id)
    };
    state.catalog.merge(vec![
        listed("a-openai", "gpt-9"),
        listed("openai", "gpt-9"),
        listed("openai", "gpt-9-mini"),
        listed("zeta", "last"),
    ]);
    state.view.model = listed("zeta", "last").model_id();
    state.open_models();
    write(&mut state, "openai/gpt-9");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, listed("openai", "gpt-9").model_id());

    state.open_models();
    write(&mut state, "gpt-9");
    press(&mut state, KeyCode::Enter);
    assert_eq!(state.view.model, listed("a-openai", "gpt-9").model_id());
}

#[test]
fn an_empty_picker_says_how_to_add_a_model() {
    let mut state = fresh();
    state.catalog = ez_models::Catalog::builtin();
    state.open_models();
    let rows = picker_frame(&mut state, Look::Void, 120, 40).0.join("\n");
    assert!(rows.contains("0 found"), "{rows}");
    assert!(
        rows.contains("No models listed yet. Write provider/model, or connect a provider with /login."),
        "{rows}"
    );
}

#[test]
fn the_picker_has_one_page_at_every_width_and_look() {
    for look in [Look::Void, Look::Term16] {
        for width in [80, 100, 120] {
            let mut state = fresh();
            state.own_model = Some(entry("swift-9"));
            state.catalog.merge(vec![entry("swift-9")]);
            state.view.model = entry("swift-9").model_id();
            state.open_models();
            let (rows, buf) = picker_frame(&mut state, look, width, 40);
            let text = rows.join("\n");
            assert!(text.contains("╭─ model "), "{look:?} {width}: {text}");
            assert!(!text.contains("sets   models"), "{text}");
            assert!(text.contains("⏎ use   ↑↓ move  providers and keys: /login"), "{text}");
            assert!(text.contains("1 found"), "{text}");
            assert!(text.contains("acme/swift-9") && text.contains("in use"), "{text}");
            assert!(!text.contains("price") && !text.contains("free"), "{text}");
            assert!(!text.contains('━'), "{text}");
            assert_eq!(rows.iter().filter(|row| row.contains("in use")).count(), 1, "{text}");
            let pal = Palette::for_look(look);
            let y = rows.iter().position(|row| row.contains("acme/swift-9"));
            assert!(y.is_some(), "{text}");
            let y = y.unwrap_or_default() as u16;
            let x = rows[y as usize].find("acme/swift-9").unwrap_or_default() as u16;
            let provider = buf.cell((x, y)).map_or_else(Default::default, |cell| cell.style().fg);
            let id = buf
                .cell((x + 5, y))
                .map_or_else(Default::default, |cell| cell.style().fg);
            assert_eq!(provider, pal.dim().fg, "{look:?} {width}");
            assert_eq!(id, pal.ink_bold().fg, "{look:?} {width}");
        }
    }
}

#[test]
fn a_long_model_name_is_clipped_in_the_middle() {
    let mut state = fresh();
    let long = ModelEntry {
        provider: "a-very-long-provider-name-that-does-not-fit".to_owned(),
        id: "a-very-long-model-name-that-does-not-fit".to_owned(),
        ..entry("swift-9")
    };
    state.catalog.merge(vec![long]);
    state.open_models();
    state.query = "a-very-long".to_owned();
    let rows = picker_frame(&mut state, Look::Void, 80, 40).0;
    let row = rows.iter().find(|row| row.contains('…'));
    assert!(row.is_some(), "{}", rows.join("\n"));
    let row = row.map_or(String::new(), |row| row.to_owned());
    assert!(row.contains("a-very-long-provider"), "{row}");
    assert!(row.contains("-does-not-fit"), "{row}");
}
