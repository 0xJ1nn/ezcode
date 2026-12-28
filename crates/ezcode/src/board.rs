//! The cards of the side panel: which there are, how large each may be, and the order you gave them.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// A card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Widget {
    /// What happens at this moment.
    Now,
    /// The files that changed.
    Changes,
    /// What is to be done.
    ToDo,
    /// How full the model's memory is.
    Context,
}

/// How much room a card takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Half the panel.
    Half,
    /// The full width.
    Wide,
    /// The full width, with its list.
    Full,
}

impl Size {
    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Half => "Half",
            Self::Wide => "Wide",
            Self::Full => "Full",
        }
    }
}

impl Widget {
    /// Every card, in the order of the design.
    pub const ALL: [Self; 4] = [Self::Now, Self::Changes, Self::ToDo, Self::Context];

    /// Its name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Now => "Now",
            Self::Changes => "Changes",
            Self::ToDo => "To do",
            Self::Context => "Context",
        }
    }

    /// The sizes it was designed for.
    pub const fn sizes(self) -> &'static [Size] {
        match self {
            Self::Now => &[Size::Wide],
            Self::Changes | Self::ToDo => &[Size::Half, Size::Full],
            Self::Context => &[Size::Half],
        }
    }

    const fn first_size(self) -> Size {
        match self {
            Self::Now => Size::Wide,
            Self::Changes | Self::ToDo => Size::Full,
            Self::Context => Size::Half,
        }
    }
}

/// The cards in their order, each with its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    cards: Vec<(Widget, Size)>,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            cards: Widget::ALL.map(|widget| (widget, widget.first_size())).into(),
        }
    }
}

impl Board {
    /// The cards line by line. Two halves share a line, and a half fills a gap above it.
    pub fn lines(&self) -> Vec<Vec<(Widget, Size)>> {
        let mut lines: Vec<Vec<(Widget, Size)>> = Vec::new();
        for card in &self.cards {
            let gap = |line: &&mut Vec<(Widget, Size)>| matches!(line[..], [(_, Size::Half)]);
            match lines.iter_mut().find(gap) {
                Some(line) if card.1 == Size::Half => line.push(*card),
                _ => lines.push(vec![*card]),
            }
        }
        lines
    }

    /// The size of a card.
    pub fn size(&self, widget: Widget) -> Size {
        let card = self.cards.iter().find(|(one, _)| *one == widget);
        card.map_or(widget.first_size(), |(_, size)| *size)
    }

    /// Gives a card another size.
    pub fn resize(&mut self, widget: Widget, to: Size) {
        if let Some((_, size)) = self.cards.iter_mut().find(|(one, _)| *one == widget) {
            *size = to;
        }
    }

    /// Moves a card one place up.
    pub fn raise(&mut self, widget: Widget) {
        if let Some(at) = self.place(widget).filter(|at| *at > 0) {
            self.cards.swap(at, at - 1);
        }
    }

    /// Moves a card one place down.
    pub fn lower(&mut self, widget: Widget) {
        if let Some(at) = self.place(widget).filter(|at| at + 1 < self.cards.len()) {
            self.cards.swap(at, at + 1);
        }
    }

    fn place(&self, widget: Widget) -> Option<usize> {
        self.cards.iter().position(|(one, _)| *one == widget)
    }

    /// Where the order and the sizes are kept: beside the file with the look of the window.
    pub fn file(look: &Path) -> PathBuf {
        look.with_file_name("widgets.json")
    }

    /// The board kept in `file`. A card that is missing there, or not known, is where the design has it.
    pub fn read(file: &Path) -> Self {
        let kept = std::fs::read(file).ok();
        let kept: Value = kept
            .and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default();
        let card = |one: &Value| {
            let is = |key: &str, name: &str| one.get(key).and_then(Value::as_str) == Some(name);
            let widget = Widget::ALL.into_iter().find(|widget| is("name", widget.name()))?;
            let size = widget.sizes().iter().find(|size| is("size", size.name()));
            Some((widget, size.copied().unwrap_or(widget.first_size())))
        };
        let mut board = Self { cards: Vec::new() };
        let known = kept.as_array().into_iter().flatten().filter_map(card);
        for card in known.chain(Self::default().cards) {
            if board.place(card.0).is_none() {
                board.cards.push(card);
            }
        }
        board
    }

    /// Keeps the board in `file`, which is whole at every moment.
    pub fn write(&self, file: &Path) -> io::Result<()> {
        let card = |(widget, size): &(Widget, Size)| json!({ "name": widget.name(), "size": size.name() });
        let kept = Value::Array(self.cards.iter().map(card).collect());
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let beside = file.with_extension("json.new");
        std::fs::write(&beside, format!("{kept:#}\n"))?;
        std::fs::rename(&beside, file)
    }
}

#[cfg(test)]
mod tests {
    use super::{Board, Size, Widget};

    #[test]
    fn halves_share_a_line_and_fill_the_gap_above_them() {
        let mut board = Board::default();
        board.resize(Widget::Changes, Size::Half);
        assert_eq!(
            board.lines(),
            [
                vec![(Widget::Now, Size::Wide)],
                vec![(Widget::Changes, Size::Half), (Widget::Context, Size::Half)],
                vec![(Widget::ToDo, Size::Full)],
            ]
        );
    }

    #[test]
    fn a_card_moves_one_place_and_stops_at_the_ends() {
        let mut board = Board::default();
        board.raise(Widget::Now);
        board.lower(Widget::Context);
        assert_eq!(board, Board::default());
        board.raise(Widget::ToDo);
        assert_eq!(board.place(Widget::ToDo), Some(1));
        board.lower(Widget::ToDo);
        assert_eq!(board, Board::default());
    }

    #[test]
    fn a_board_is_kept_and_what_is_wrong_in_the_file_is_left_out() -> std::io::Result<()> {
        let file = std::env::temp_dir().join(format!("ezcode-board-{}.json", std::process::id()));
        assert_eq!(Board::read(&file), Board::default());
        let mut board = Board::default();
        board.resize(Widget::ToDo, Size::Half);
        board.raise(Widget::Context);
        board.write(&file)?;
        assert_eq!(Board::read(&file), board);
        std::fs::write(
            &file,
            r#"[{"name":"Weather","size":"Half"},{"name":"Context","size":"Full"},{"name":"Context"}]"#,
        )?;
        let read = Board::read(&file);
        assert_eq!((read.place(Widget::Context), read.cards.len()), (Some(0), 4));
        assert_eq!(read.size(Widget::Context), Size::Half);
        std::fs::remove_file(&file)
    }
}
