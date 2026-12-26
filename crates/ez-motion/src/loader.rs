//! Core frame and loader types shared by every animation in `ez-motion`.

/// Visual tone for one cell; surfaces map tones to their active palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Primary foreground ink.
    Ink,
    /// Ordinary text, between ink and the muted tone.
    Text,
    /// Muted foreground ink.
    Dim,
    /// Active accent colour.
    Accent,
}

/// One cell in a rendered animation frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The glyph placed in this cell.
    pub ch: char,
    /// The visual tone for this glyph.
    pub tone: Tone,
}

impl Cell {
    /// A blank cell using the primary tone.
    pub const BLANK: Self = Self {
        ch: ' ',
        tone: Tone::Ink,
    };

    /// Creates a cell with the given glyph and tone.
    pub const fn new(ch: char, tone: Tone) -> Self {
        Self { ch, tone }
    }
}

/// A rectangular grid of character cells returned by a loader at one timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Width of the frame in columns.
    pub width: u16,
    /// Height of the frame in rows.
    pub height: u16,
    /// Row-major cells of length `width * height`.
    pub rows: Vec<Vec<Cell>>,
}

impl Frame {
    /// Allocates a blank frame of the given size.
    pub fn blank(width: u16, height: u16) -> Self {
        let row = vec![Cell::BLANK; usize::from(width)];
        Self {
            width,
            height,
            rows: vec![row; usize::from(height)],
        }
    }

    /// Writes a cell when coordinates lie inside the frame bounds.
    pub fn set(&mut self, x: usize, y: usize, ch: char, tone: Tone) {
        if let Some(cell) = self.rows.get_mut(y).and_then(|row| row.get_mut(x)) {
            *cell = Cell::new(ch, tone);
        }
    }

    /// Writes ASCII or Unicode text starting at `(x, y)` with one tone.
    pub fn put_str(&mut self, x: usize, y: usize, text: &str, tone: Tone) {
        for (offset, ch) in text.chars().enumerate() {
            self.set(x.saturating_add(offset), y, ch, tone);
        }
    }

    /// Renders the frame as plain newline-separated lines without tone tags.
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for (index, row) in self.rows.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            for cell in row {
                out.push(cell.ch);
            }
        }
        out
    }

    /// Renders the frame's tone grid as `A` (accent), `D` (dim), `T` (text), `I` (ink), or space.
    pub fn to_tone_text(&self) -> String {
        let mut out = String::new();
        for (index, row) in self.rows.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            for cell in row {
                let code = if cell.ch == ' ' {
                    ' '
                } else {
                    match cell.tone {
                        Tone::Ink => 'I',
                        Tone::Text => 'T',
                        Tone::Dim => 'D',
                        Tone::Accent => 'A',
                    }
                };
                out.push(code);
            }
        }
        out
    }
}

/// One registered animation as a pure function of time and viewport size.
#[derive(Debug, Clone, Copy)]
pub struct Loader {
    /// Stable identifier such as `torus` or `braille`.
    pub id: &'static str,
    /// Human-readable display label shown in the gallery.
    pub label: &'static str,
    /// Recommended frame rate in frames per second.
    pub fps: u32,
    /// Pure frame renderer for timestamp `t_ms` and cell dimensions.
    pub frame: fn(t_ms: u64, width: u16, height: u16) -> Frame,
}
