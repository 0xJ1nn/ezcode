//! `@` in the prompt: the project's files, found by a few letters of their path.

use ez_core::images::mention;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::prompt::popup::{self, Popup};
use crate::store::AppState;
use crate::theme::{Hue, Palette};

/// The word being written at the caret when it starts with `@`: where it starts, in characters, and what
/// follows the sign.
pub fn query(input: &str, caret: usize) -> Option<(usize, String)> {
    let letters: Vec<char> = input.chars().take(caret).collect();
    let start = letters.iter().rposition(|ch| ch.is_whitespace()).map_or(0, |at| at + 1);
    (letters.get(start) == Some(&'@')).then(|| (start, letters[start + 1..].iter().collect()))
}

/// The files that fit what is written, the likeliest first.
pub fn candidates(state: &AppState) -> Vec<&str> {
    if state.view.slash_closed {
        return Vec::new();
    }
    match query(&state.view.input, state.view.input_cursor) {
        Some((_, query)) => rank(&state.view.project_files, &query),
        None => Vec::new(),
    }
}

/// How many are worth offering; more letters find the rest.
const OFFERED: usize = 50;

fn rank<'a>(files: &'a [String], query: &str) -> Vec<&'a str> {
    let query = query.to_lowercase();
    let mut found: Vec<(u8, usize, &str)> = files
        .iter()
        .filter_map(|path| Some((fit(&path.to_lowercase(), &query)?, path.len(), path.as_str())))
        .collect();
    found.sort_unstable();
    found.truncate(OFFERED);
    found.into_iter().map(|(.., path)| path).collect()
}

/// How well a path fits, 0 best. `None` when the letters are not in it in order.
fn fit(path: &str, query: &str) -> Option<u8> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with(query) {
        return Some(0);
    }
    if name.contains(query) {
        return Some(1);
    }
    if path.contains(query) {
        return Some(2);
    }
    let mut letters = path.chars();
    query.chars().all(|letter| letters.any(|ch| ch == letter)).then_some(3)
}

/// Writes the picked file in place of what was typed after `@`.
pub fn accept(state: &mut AppState, picked: usize) {
    let Some((start, query)) = query(&state.view.input, state.view.input_cursor) else {
        return;
    };
    let Some(path) = candidates(state).get(picked).map(|path| (*path).to_owned()) else {
        return;
    };
    let mut letters: Vec<char> = state.view.input.chars().collect();
    let word: Vec<char> = format!("{} ", mention(&path)).chars().collect();
    let caret = start + word.len();
    letters.splice(start..start + 1 + query.chars().count(), word);
    state.view.input = letters.into_iter().collect();
    state.view.input_cursor = caret;
    state.view.slash_pick = 0;
    state.end_recall();
}

/// Draws the files over the prompt while one is being named.
pub(super) fn draw(buf: &mut Buffer, prompt: Rect, state: &mut AppState, pal: Palette) {
    let found = candidates(state);
    if found.is_empty() {
        return;
    }
    let popup = Popup {
        title: "files",
        hue: Hue::Warn,
        rows: found.into_iter().map(|path| (path, "")).collect(),
        picked: state.view.slash_pick,
        names: 0,
    };
    for (place, index) in popup::draw(buf, prompt, &popup, pal) {
        state.add_hit(place, format!("at:{index}"));
    }
}

#[cfg(test)]
mod tests {
    use super::{query, rank};

    #[test]
    fn a_word_counts_only_at_its_start_and_at_the_caret() {
        assert_eq!(query("fix @src/a", 10), Some((4, "src/a".to_owned())));
        assert_eq!(query("fix @src/a", 6), Some((4, "s".to_owned())));
        assert_eq!(query("@", 1), Some((0, String::new())));
        assert_eq!(query("me@example.com", 14), None);
        assert_eq!(query("@a b", 4), None);
    }

    #[test]
    fn names_come_before_folders_and_letters_in_order_still_find() {
        let files = ["src/cart/mod.rs", "src/lib.rs", "tests/cart.rs", "docs/old-cart.md"].map(str::to_owned);
        assert_eq!(
            rank(&files, "Cart"),
            ["tests/cart.rs", "docs/old-cart.md", "src/cart/mod.rs"]
        );
        assert_eq!(rank(&files, "slb"), ["src/lib.rs"]);
        assert!(rank(&files, "zzz").is_empty());
        assert_eq!(rank(&files, "").len(), 4);
    }
}
