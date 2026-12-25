//! Cursor-aware prompt input buffer editing, paste folding and history recall helpers.

use crate::prompt::paste::{self, PasteTag};
use crate::store::{AppState, SessionView};

impl SessionView {
    /// Puts back what was being written, folded like a paste when it is long.
    pub(super) fn write_draft(&mut self, text: &str) {
        let token = paste::folds(text).then(|| paste::allocate(&self.pastes)).flatten();
        self.input = token.map_or_else(|| text.to_owned(), String::from);
        self.input_kept.clone_from(&self.input);
        self.input_cursor = self.input.chars().count();
        self.pastes.extend(token.map(|token| PasteTag {
            token,
            text: text.to_owned(),
        }));
    }
}

impl AppState {
    /// Inserts text at `input_cursor` and advances the cursor.
    pub fn insert_input(&mut self, text: &str) {
        let byte_idx = char_to_byte(&self.view.input, self.view.input_cursor);
        self.view.input.insert_str(byte_idx, text);
        self.view.input_cursor += text.chars().count();
        self.end_recall();
        self.reset_slash_ui();
    }

    /// Inserts a pasted text, folding long or tall pastes into a single-character tag.
    pub fn insert_paste(&mut self, text: &str) {
        if !paste::folds(text) {
            self.insert_input(text);
            return;
        }
        let Some(token) = paste::allocate(&self.view.pastes) else {
            self.insert_input(text);
            return;
        };
        self.view.pastes.push(PasteTag {
            token,
            text: text.to_owned(),
        });
        self.insert_input(&token.to_string());
    }

    /// Expands folded paste tags back into their full text.
    pub fn expand_input(&self) -> String {
        paste::open(&self.view.input, &self.view.pastes)
    }

    /// Removes the character immediately before `input_cursor`.
    pub fn backspace_input(&mut self) {
        if self.view.input_cursor == 0 {
            return;
        }
        let end = char_to_byte(&self.view.input, self.view.input_cursor);
        let start = char_to_byte(&self.view.input, self.view.input_cursor - 1);
        let removed = self.view.input[start..end].to_owned();
        self.view.input.replace_range(start..end, "");
        self.view.input_cursor -= 1;
        self.forget_pastes(&removed);
        self.end_recall();
        self.reset_slash_ui();
    }

    /// Removes the character at `input_cursor`.
    pub fn delete_input(&mut self) {
        let len = self.view.input.chars().count();
        if self.view.input_cursor >= len {
            return;
        }
        let start = char_to_byte(&self.view.input, self.view.input_cursor);
        let end = char_to_byte(&self.view.input, self.view.input_cursor + 1);
        let removed = self.view.input[start..end].to_owned();
        self.view.input.replace_range(start..end, "");
        self.forget_pastes(&removed);
        self.end_recall();
        self.reset_slash_ui();
    }

    /// Deletes the word immediately before `input_cursor`.
    pub fn delete_word_back(&mut self) {
        let chars: Vec<char> = self.view.input.chars().collect();
        let at = self.view.input_cursor.min(chars.len());
        let cur = word_start(&chars, at);
        if cur == at {
            return;
        }
        let start = char_to_byte(&self.view.input, cur);
        let end = char_to_byte(&self.view.input, self.view.input_cursor);
        let removed = self.view.input[start..end].to_owned();
        self.view.input.replace_range(start..end, "");
        self.view.input_cursor = cur;
        self.forget_pastes(&removed);
        self.end_recall();
        self.reset_slash_ui();
    }

    /// Clears `input`, paste tags and resets `input_cursor` to zero.
    pub fn clear_input(&mut self) {
        self.view.input.clear();
        self.view.input_cursor = 0;
        self.view.pastes.clear();
        self.end_recall();
        self.reset_slash_ui();
    }

    /// Moves `input_cursor` to the previous character boundary.
    pub fn cursor_left(&mut self) {
        self.view.input_cursor = self.view.input_cursor.saturating_sub(1);
    }

    /// Moves `input_cursor` to the next character boundary.
    pub fn cursor_right(&mut self) {
        let len = self.view.input.chars().count();
        self.view.input_cursor = (self.view.input_cursor + 1).min(len);
    }

    /// Recalls the previous entry in `input_history` on `Up`.
    pub fn history_prev(&mut self) {
        if self.input_history.is_empty() {
            return;
        }
        let next = match self.view.history_idx {
            None => {
                self.view.history_draft = Some((self.view.input.clone(), self.view.pastes.clone()));
                self.input_history.len() - 1
            }
            Some(idx) => idx.saturating_sub(1),
        };
        self.view.history_idx = Some(next);
        self.replace_with_history(next);
    }

    /// Advances forward in `input_history` on `Down`, giving the draft back past the latest entry.
    pub fn history_next(&mut self) {
        let Some(idx) = self.view.history_idx else {
            return;
        };
        if idx + 1 >= self.input_history.len() {
            let (draft, pastes) = self.view.history_draft.take().unwrap_or_default();
            self.view.input = draft;
            self.view.pastes = pastes;
            self.view.input_cursor = self.view.input.chars().count();
            self.view.history_idx = None;
            self.reset_slash_ui();
        } else {
            let next = idx + 1;
            self.view.history_idx = Some(next);
            self.replace_with_history(next);
        }
    }

    /// Opens a folded paste token in place and drops its tag.
    pub fn open_paste(&mut self, token: char) {
        let (next, caret) = paste::unfold(&self.view.input, self.view.input_cursor, &self.view.pastes, token);
        if next == self.view.input {
            return;
        }
        self.view.input = next;
        self.view.input_cursor = caret;
        self.view.pastes.retain(|tag| tag.token != token);
        self.end_recall();
        self.reset_slash_ui();
    }

    /// What was recalled from the history is now the user's own text.
    pub(crate) fn end_recall(&mut self) {
        self.view.history_idx = None;
        self.view.history_draft = None;
    }

    fn replace_with_history(&mut self, idx: usize) {
        let Some(text) = self.input_history.get(idx).cloned() else {
            return;
        };
        self.view.input = text;
        self.view.input_cursor = self.view.input.chars().count();
        self.view.pastes.clear();
        self.reset_slash_ui();
    }

    fn forget_pastes(&mut self, removed: &str) {
        self.view
            .pastes
            .retain(|tag| !removed.chars().any(|ch| ch == tag.token));
    }

    fn reset_slash_ui(&mut self) {
        self.view.slash_pick = 0;
        self.view.slash_closed = false;
    }
}

/// Deletes the last word of `text`, with no cursor in the field.
pub fn delete_last_word(text: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    let start = word_start(&chars, chars.len());
    let byte = char_to_byte(text, start);
    text.truncate(byte);
}

fn word_start(chars: &[char], end: usize) -> usize {
    let mut cur = end;
    while cur > 0 && chars[cur - 1].is_whitespace() {
        cur -= 1;
    }
    while cur > 0 && !chars[cur - 1].is_whitespace() {
        cur -= 1;
    }
    cur
}

/// Converts a character offset into a UTF-8 byte index clamped to `s.len()`.
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}
