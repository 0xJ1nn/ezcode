//! Writes frames with as few bytes as they need, which a slow connection feels.
//!
//! Only what changes from one cell to the next is sent: a new surface does not repeat the colour of the letters, and
//! an empty cell needs no letter colour at all.

use std::io::{self, Write};

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Attribute, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor};
use ratatui::backend::{Backend, ClearType, CrosstermBackend, IntoCrossterm, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Modifier};

/// The terminal, written to sparingly.
pub(super) struct Lean<W: Write> {
    inner: CrosstermBackend<W>,
}

impl<W: Write> Lean<W> {
    pub(super) const fn new(writer: W) -> Self {
        Self {
            inner: CrosstermBackend::new(writer),
        }
    }
}

impl<W: Write> Write for Lean<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.inner.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Write::flush(&mut self.inner)
    }
}

/// What makes the letter of an empty cell visible.
const DRAWN: Modifier = Modifier::UNDERLINED
    .union(Modifier::REVERSED)
    .union(Modifier::CROSSED_OUT);

const ATTRIBUTES: [(Modifier, Attribute); 6] = [
    (Modifier::BOLD, Attribute::Bold),
    (Modifier::DIM, Attribute::Dim),
    (Modifier::ITALIC, Attribute::Italic),
    (Modifier::UNDERLINED, Attribute::Underlined),
    (Modifier::REVERSED, Attribute::Reverse),
    (Modifier::CROSSED_OUT, Attribute::CrossedOut),
];

impl<W: Write> Backend for Lean<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let (mut fg, mut bg, mut held) = (Color::Reset, Color::Reset, Modifier::empty());
        let mut next = None;
        for (x, y, cell) in content {
            if next != Some((x, y)) {
                queue!(self.inner, MoveTo(x, y))?;
            }
            next = Some((x + 1, y));
            if held != cell.modifier {
                if !(held - cell.modifier).is_empty() {
                    // Taking one attribute away takes them all, and the colours.
                    queue!(self.inner, SetAttribute(Attribute::Reset))?;
                    (fg, bg, held) = (Color::Reset, Color::Reset, Modifier::empty());
                }
                for (modifier, attribute) in ATTRIBUTES {
                    if (cell.modifier - held).contains(modifier) {
                        queue!(self.inner, SetAttribute(attribute))?;
                    }
                }
                held = cell.modifier;
            }
            let empty = cell.symbol() == " " && !held.intersects(DRAWN);
            if cell.fg != fg && !empty {
                queue!(self.inner, SetForegroundColor(cell.fg.into_crossterm()))?;
                fg = cell.fg;
            }
            if cell.bg != bg {
                queue!(self.inner, SetBackgroundColor(cell.bg.into_crossterm()))?;
                bg = cell.bg;
            }
            queue!(self.inner, Print(cell.symbol()))?;
        }
        if next.is_some() {
            queue!(self.inner, ResetColor, SetAttribute(Attribute::Reset))?;
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.inner.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.inner.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.inner.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.inner.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.inner.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.inner.clear_region(clear_type)
    }

    fn append_lines(&mut self, lines: u16) -> io::Result<()> {
        self.inner.append_lines(lines)
    }

    fn size(&self) -> io::Result<Size> {
        self.inner.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.inner.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.inner)
    }
}

#[cfg(test)]
mod tests {
    use ratatui::backend::Backend;
    use ratatui::buffer::Cell;
    use ratatui::style::{Color, Modifier, Style};

    use super::Lean;

    fn written(cells: &[(u16, &str, Style)]) -> String {
        // The assertions below expect colour codes, whatever NO_COLOR says about the terminal doing the test.
        crossterm::style::force_color_output(true);
        let cells: Vec<(u16, Cell)> = cells
            .iter()
            .map(|(x, text, style)| {
                let mut cell = Cell::default();
                cell.set_symbol(text).set_style(*style);
                (*x, cell)
            })
            .collect();
        let mut out = Vec::new();
        let mut backend = Lean::new(&mut out);
        assert!(backend.draw(cells.iter().map(|(x, cell)| (*x, 0, cell))).is_ok());
        String::from_utf8_lossy(&out).replace('\x1b', "^")
    }

    #[test]
    fn only_what_changes_is_sent() {
        let (red, blue) = (Color::Rgb(200, 0, 0), Color::Rgb(0, 0, 200));
        let on = |fg, bg| Style::new().fg(fg).bg(bg);
        let text = written(&[
            (0, "a", on(red, blue)),
            (1, " ", on(blue, blue)),
            (2, "b", on(red, red)),
        ]);
        assert_eq!(text, "^[1;1H^[38;2;200;0;0m^[48;2;0;0;200ma ^[48;2;200;0;0mb^[0m^[0m");
        assert_eq!(written(&[]), "");
    }

    #[test]
    fn an_attribute_that_ends_brings_the_colours_back() {
        let red = Style::new().fg(Color::Rgb(200, 0, 0));
        let bold = red.add_modifier(Modifier::BOLD);
        let text = written(&[(3, "a", bold), (4, "b", red), (7, "c", red)]);
        assert_eq!(text, "^[1;4H^[1m^[38;2;200;0;0ma^[0m^[38;2;200;0;0mb^[1;8Hc^[0m^[0m");
    }
}
