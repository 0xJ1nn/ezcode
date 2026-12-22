//! Painting the prompt's text: its visible lines, paste tags, coloured words and the caret.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::prompt::PromptLayout;
use crate::prompt::wrap::char_width;
use crate::theme::Palette;

/// Paints into the prompt's text area and never outside it.
pub(super) struct Painter<'a> {
    /// Target buffer.
    pub buf: &'a mut Buffer,
    /// The cells the text may use.
    pub area: Rect,
    /// Active palette.
    pub pal: Palette,
    /// What the text sits on.
    pub surface: Color,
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
            let chars: Vec<char> = line.chars().collect();
            let tokens = lay.tokens.get(*start..).unwrap_or_default();
            self.line(y, &chars, tokens, &mut tags);
            if index == lay.wrapped.row {
                self.caret(y, lay.wrapped.col as u16, &chars);
            }
        }
        tags
    }

    fn line(&mut self, y: u16, chars: &[char], tokens: &[Option<char>], tags: &mut Vec<(Rect, char)>) {
        let named = names(chars);
        let mut x = self.area.x;
        for (index, ch) in chars.iter().enumerate() {
            let width = char_width(*ch).max(1) as u16;
            let token = tokens.get(index).copied().flatten();
            let style = match token {
                Some(_) => self.pal.cyan().bg(self.pal.s3),
                None if named[index] => self.pal.cyan().bg(self.surface),
                None => self.pal.ink().bg(self.surface),
            };
            self.cell(x, y, *ch, width, style);
            if let Some(token) = token {
                match tags.last_mut() {
                    Some((rect, last)) if *last == token && rect.y == y && rect.right() == x => rect.width += width,
                    _ => tags.push((Rect::new(x, y, width, 1), token)),
                }
            }
            x = x.saturating_add(width);
        }
    }

    /// The caret: a bar where nothing is written, the character itself reversed where something is.
    fn caret(&mut self, y: u16, column: u16, chars: &[char]) {
        let mut at = 0u16;
        let under = chars.iter().find(|ch| {
            let here = at == column;
            at += char_width(**ch).max(1) as u16;
            here
        });
        let x = self.area.x.saturating_add(column);
        match under {
            Some(ch) if !ch.is_whitespace() => {
                self.cell(x, y, *ch, char_width(*ch).max(1) as u16, self.pal.acc_rev());
            }
            _ => self.cell(x, y, '▌', 1, self.pal.acc().bg(self.surface)),
        }
    }

    fn cell(&mut self, x: u16, y: u16, ch: char, width: u16, style: Style) {
        for step in 0..width {
            if x + step < self.area.right()
                && let Some(cell) = self.buf.cell_mut((x + step, y))
            {
                cell.set_char(if step == 0 { ch } else { ' ' }).set_style(style);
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
