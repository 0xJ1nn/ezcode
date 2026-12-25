//! Bracketed paste, image mentions, and text filters.

use std::path::Path;

use ez_core::images::{is_image, mention, words};

use crate::input::prompt_screen;
use crate::store::{AppState, Screen};

/// Handles bracketed paste events for API key entry, search queries, and the prompt buffer.
pub fn handle_paste(state: &mut AppState, text: &str) {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    if state.view.queued.is_empty() {
        state.queue_focus = None;
    }
    if state.screen == Screen::Quit
        || (state.screen == Screen::Keys && state.tab != 0)
        || (state.screen == Screen::Session && state.queue_focus.is_some())
    {
        return;
    }
    if state.screen == Screen::Login {
        // Before the field is open a pasted key would land in the hidden prompt and its saved draft.
        if state.login_editing {
            state.login_input.extend(normalized.chars().filter(|ch| *ch != '\n'));
        }
        return;
    }
    if state.find.is_some() && state.screen == Screen::Session {
        let line = normalized.replace('\n', " ");
        state.find_for(|query| query.push_str(&line));
        return;
    }
    if is_text_filter_screen(state) {
        let single_line: String = normalized.chars().filter(|ch| *ch != '\n').collect();
        search(state, &single_line);
        return;
    }
    if !prompt_screen(state.screen) {
        return;
    }
    match dropped_images(&normalized) {
        Some(mentions) => state.insert_input(&mentions),
        None => state.insert_paste(&normalized),
    }
}

/// Screens whose keys and pastes narrow a list instead of editing the prompt.
pub(super) fn is_text_filter_screen(state: &AppState) -> bool {
    matches!(state.screen, Screen::Palette | Screen::Sessions | Screen::Models)
        || (state.screen == Screen::Keys && state.tab == 0)
}

/// Adds to what is searched for. In the model picker that is always a model, whatever tab is open.
pub(super) fn search(state: &mut AppState, text: &str) {
    if state.screen == Screen::Models && state.tab % 3 != 1 {
        state.tab = 1;
        state.selected = 0;
    }
    if state.screen == Screen::Keys {
        state.page_scroll = 0;
    }
    state.query.push_str(text);
}

/// The mentions for a paste that is only paths of image files, which is what a terminal pastes for dropped files.
fn dropped_images(text: &str) -> Option<String> {
    let text = text.trim();
    let there = |path: &String| is_image(path) && Path::new(path).is_absolute() && Path::new(path).is_file();
    let unquoted = text.trim_matches(['\'', '"']).to_owned();
    let paths = if there(&unquoted) { vec![unquoted] } else { words(text) };
    let dropped = !paths.is_empty() && paths.iter().all(there);
    dropped.then(|| paths.iter().map(|path| mention(path) + " ").collect())
}
