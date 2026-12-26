//! Painting the prompt's text: its visible lines, paste tags, coloured words and the caret.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::prompt::PromptLayout;
use crate::prompt::wrap::graphemes;
use crate::theme::Palette;

/// Paints into the prompt's text area and never outside it.
pub(super) struct Painter<'a> {
    /// Target buffer.
    pub buf: &'a mut Buffer,
    /// The cells the text may use.
    pub area: Rect,
    /// Active palette.
    pub pal: Palette,
}

impl Painter<'_> {
    /// Paints the visible lines and the caret. Returns where each paste tag is, to click on.
    pub fn text(&mut self, lay: &PromptLayout) -> Vec<(Rect, char)> {
        let mut tags = Vec::new();
        for (visible, index) in (lay.off..lay.off + lay.view).enumerate() {
            let (Some(line), Some(start)) = (lay.wrapped.lines.get(index), lay.wrapped.starts.get(index)) else {
                break;
            };
            let y = self.area.y + visible as u16;
            let tokens = lay.tokens.get(*start..).unwrap_or_default();
            self.line(y, line, tokens, &mut tags);
            if index == lay.wrapped.row {
                self.caret(y, lay.wrapped.col as u16, line);
            }
        }
        tags
    }

    fn line(&mut self, y: u16, line: &str, tokens: &[Option<char>], tags: &mut Vec<(Rect, char)>) {
        let chars: Vec<char> = line.chars().collect();
        let named = names(&chars);
        let mut x = self.area.x;
        let mut at = 0usize;
        for (glyph, width) in graphemes(line) {
            let width = width.max(1) as u16;
            let token = tokens.get(at).copied().flatten();
            let style = match token {
                Some(_) => self.pal.cyan().bg(self.pal.s3),
                None if named.get(at).copied().unwrap_or(false) => self.pal.cyan(),
                None => self.pal.ink(),
            };
            self.cell(x, y, glyph, width, style);
            if let Some(token) = token {
                match tags.last_mut() {
                    Some((rect, last)) if *last == token && rect.y == y && rect.right() == x => rect.width += width,
                    _ => tags.push((Rect::new(x, y, width, 1), token)),
                }
            }
            x = x.saturating_add(width);
            at += glyph.chars().count();
        }
    }

    /// The caret: a bar where nothing is written, the character itself reversed where something is.
    fn caret(&mut self, y: u16, column: u16, line: &str) {
        let mut at = 0u16;
        let mut under = None;
        for (glyph, width) in graphemes(line) {
            if at == column {
                under = Some((glyph, width.max(1) as u16));
                break;
            }
            at = at.saturating_add(width as u16);
        }
        let x = self.area.x.saturating_add(column);
        match under {
            Some((glyph, width)) if !glyph.trim().is_empty() => {
                self.cell(x, y, glyph, width, self.pal.acc_rev());
            }
            _ => self.cell(x, y, "▌", 1, self.pal.acc()),
        }
    }

    fn cell(&mut self, x: u16, y: u16, glyph: &str, width: u16, style: Style) {
        for step in 0..width {
            if x + step < self.area.right()
                && let Some(cell) = self.buf.cell_mut((x + step, y))
            {
                cell.set_symbol(if step == 0 { glyph } else { " " }).set_style(style);
            }
        }
    }
}

/// Marks the characters of each word that names a command or a file: `/models`, `@src/a.rs`.
fn names(chars: &[char]) -> Vec<bool> {
    let mut marks = vec![false; chars.len()];
    let mut start = 0;
    for word in chars.split_inclusive(|ch| ch.is_whitespace()) {
        let body = word.iter().skip(1).take_while(|ch| is_name_char(**ch)).count();
        if matches!(word.first(), Some('@' | '/')) && body > 0 {
            marks[start..=start + body].fill(true);
        }
        start += word.len();
    }
    marks
}

fn is_name_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '/' | '-')
}
