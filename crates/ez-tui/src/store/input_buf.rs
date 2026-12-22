//! Cursor-aware prompt input buffer editing, paste folding and history recall helpers.

use crate::prompt::paste::{self, PasteTag};
use crate::store::AppState;

impl AppState {
    /// Inserts text at `input_cursor` and advances the cursor.
    pub fn insert_input(&mut self, text: &str) {
        let byte_idx = char_to_byte(&self.input, self.input_cursor);
        self.input.insert_str(byte_idx, text);
        self.input_cursor += text.chars().count();
        self.history_idx = None;
        self.reset_slash_ui();
    }

    /// Inserts a pasted text, folding long or tall pastes into a single-character tag.
    pub fn insert_paste(&mut self, text: &str) {
        if !paste::folds(text) {
            self.insert_input(text);
            return;
        }
        let Some(token) = paste::allocate(&self.pastes) else {
            self.insert_input(text);
            return;
        };
        self.pastes.push(PasteTag {
            token,
            text: text.to_owned(),
        });
        self.insert_input(&token.to_string());
    }

    /// Expands folded paste tags back into their full text.
    pub fn expand_input(&self) -> String {
        paste::open(&self.input, &self.pastes)
    }

    /// Removes the character immediately before `input_cursor`.
    pub fn backspace_input(&mut self) {
        if self.input_cursor == 0 {
            return;
        }
        let end = char_to_byte(&self.input, self.input_cursor);
        let start = char_to_byte(&self.input, self.input_cursor - 1);
        let removed = self.input[start..end].to_owned();
        self.input.replace_range(start..end, "");
        self.input_cursor -= 1;
        self.forget_pastes(&removed);
        self.reset_slash_ui();
    }

    /// Removes the character at `input_cursor`.
    pub fn delete_input(&mut self) {
        let len = self.input.chars().count();
        if self.input_cursor >= len {
            return;
        }
        let start = char_to_byte(&self.input, self.input_cursor);
        let end = char_to_byte(&self.input, self.input_cursor + 1);
        let removed = self.input[start..end].to_owned();
        self.input.replace_range(start..end, "");
        self.forget_pastes(&removed);
        self.reset_slash_ui();
    }

    /// Deletes the word immediately before `input_cursor`.
    pub fn delete_word_back(&mut self) {
        let chars: Vec<char> = self.input.chars().collect();
        let mut cur = self.input_cursor.min(chars.len());
        while cur > 0 && chars[cur - 1].is_whitespace() {
            cur -= 1;
        }
        while cur > 0 && !chars[cur - 1].is_whitespace() {
            cur -= 1;
        }
        let start = char_to_byte(&self.input, cur);
        let end = char_to_byte(&self.input, self.input_cursor);
        let removed = self.input[start..end].to_owned();
        self.input.replace_range(start..end, "");
        self.input_cursor = cur;
        self.forget_pastes(&removed);
        self.reset_slash_ui();
    }

    /// Clears `input`, paste tags and resets `input_cursor` to zero.
    pub fn clear_input(&mut self) {
        self.input.clear();
        self.input_cursor = 0;
        self.pastes.clear();
        self.history_idx = None;
        self.reset_slash_ui();
    }

    /// Moves `input_cursor` to the previous character boundary.
    pub fn cursor_left(&mut self) {
        self.input_cursor = self.input_cursor.saturating_sub(1);
    }

    /// Moves `input_cursor` to the next character boundary.
    pub fn cursor_right(&mut self) {
        let len = self.input.chars().count();
        self.input_cursor = (self.input_cursor + 1).min(len);
    }

    /// Recalls the previous entry in `input_history` on `Up`.
    pub fn history_prev(&mut self) {
        if self.input_history.is_empty() {
            return;
        }
        let next = match self.history_idx {
            None => self.input_history.len() - 1,
            Some(idx) => idx.saturating_sub(1),
        };
        self.history_idx = Some(next);
        self.replace_with_history(next);
    }

    /// Advances forward in `input_history` on `Down`, clearing when past the latest entry.
    pub fn history_next(&mut self) {
        let Some(idx) = self.history_idx else {
            return;
        };
        if idx + 1 >= self.input_history.len() {
            self.clear_input();
        } else {
            let next = idx + 1;
            self.history_idx = Some(next);
            self.replace_with_history(next);
        }
    }

    /// Opens a folded paste token in place and drops its tag.
    pub fn open_paste(&mut self, token: char) {
        let (next, caret) = paste::unfold(&self.input, self.input_cursor, &self.pastes, token);
        if next == self.input {
            return;
        }
        self.input = next;
        self.input_cursor = caret;
        self.pastes.retain(|tag| tag.token != token);
        self.reset_slash_ui();
    }

    fn replace_with_history(&mut self, idx: usize) {
        let Some(text) = self.input_history.get(idx).cloned() else {
            return;
        };
        self.input = text;
        self.input_cursor = self.input.chars().count();
        self.pastes.clear();
        self.reset_slash_ui();
    }

    fn forget_pastes(&mut self, removed: &str) {
        self.pastes.retain(|tag| !removed.chars().any(|ch| ch == tag.token));
    }

    fn reset_slash_ui(&mut self) {
        self.slash_pick = 0;
        self.slash_closed = false;
    }
}

/// Converts a character offset into a UTF-8 byte index clamped to `s.len()`.
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}
