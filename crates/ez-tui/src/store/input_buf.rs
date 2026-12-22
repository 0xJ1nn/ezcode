//! Cursor-aware prompt input buffer editing and history recall helpers.

use crate::store::AppState;

impl AppState {
    /// Inserts text at `input_cursor` and advances the cursor.
    pub fn insert_input(&mut self, text: &str) {
        let byte_idx = char_to_byte(&self.input, self.input_cursor);
        self.input.insert_str(byte_idx, text);
        self.input_cursor += text.chars().count();
        self.history_idx = None;
    }

    /// Removes the character immediately before `input_cursor`.
    pub fn backspace_input(&mut self) {
        if self.input_cursor == 0 {
            return;
        }
        let end = char_to_byte(&self.input, self.input_cursor);
        let start = char_to_byte(&self.input, self.input_cursor - 1);
        self.input.replace_range(start..end, "");
        self.input_cursor -= 1;
    }

    /// Removes the character at `input_cursor`.
    pub fn delete_input(&mut self) {
        let len = self.input.chars().count();
        if self.input_cursor >= len {
            return;
        }
        let start = char_to_byte(&self.input, self.input_cursor);
        let end = char_to_byte(&self.input, self.input_cursor + 1);
        self.input.replace_range(start..end, "");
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
        self.input.replace_range(start..end, "");
        self.input_cursor = cur;
    }

    /// Clears `input` and resets `input_cursor` to zero.
    pub fn clear_input(&mut self) {
        self.input.clear();
        self.input_cursor = 0;
        self.history_idx = None;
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
        self.input = self.input_history[next].clone();
        self.input_cursor = self.input.chars().count();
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
            self.input = self.input_history[next].clone();
            self.input_cursor = self.input.chars().count();
        }
    }
}

/// Converts a character offset into a UTF-8 byte index clamped to `s.len()`.
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
}
