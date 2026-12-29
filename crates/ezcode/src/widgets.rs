//! The sheet from which cards are put on the side panel.

use std::io;
use std::path::{Path, PathBuf};

use rune::{El, ScrollSpec, Tx, col, row, text};

use crate::board::{Size, Widget};
use crate::look::{Look, MEDIUM, SMALL, head};
use crate::parts::{body, icon_button, quiet_button, raised_button};
use crate::window::Window;
use crate::{cards, icons, panel};

/// The width of the sheet, and the space at its sides.
pub const WIDE: f32 = 800.0;
const SIDE: f32 = 24.0;
/// How many cards stand side by side, the space between them, and how high they are.
const ACROSS: usize = 3;
const BETWEEN: f32 = 16.0;
const HIGH: f32 = 184.0;

/// The file of the note: beside the one with the look of the window.
pub fn note(look: &Path) -> PathBuf {
    look.with_file_name("note.txt")
}

fn write(file: &Path, words: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let beside = file.with_extension("txt.new");
    std::fs::write(&beside, words)?;
    std::fs::rename(&beside, file)
}

impl Window {
    /// Keeps the note for the next start.
    pub(crate) fn keep_note(&mut self, tx: &mut Tx) {
        let Some(look) = &self.kept else { return };
        if let Err(error) = write(&note(look), &self.note.text) {
            self.say(format!("The note could not be kept: {error}"), true, tx);
        }
    }
}

/// The whole sheet.
pub fn sheet(window: &Window, look: &Look) -> El {
    let title = text("Widgets")
        .font(head(20.0, 500.0, 28.0, -0.2))
        .color(look.ink)
        .role("heading")
        .grow(1.0);
    let close = icon_button("close-sheet", &icons::CLOSE, "Close", look.mut_, look);
    let top = row()
        .w_full()
        .h(56.0)
        .pl(SIDE)
        .pr(16.0)
        .center_y()
        .child(title)
        .child(close.on_press(|window: &mut Window| window.over = None));
    let group = text("Core").font(MEDIUM).color(look.ink).role("heading");
    let lines = Widget::ALL.chunks(ACROSS).map(|line| {
        let line = line.iter().map(|widget| choice(*widget, window, look));
        row().w_full().gap(BETWEEN).items_start().children(line)
    });
    let all = col()
        .w_full()
        .pt(8.0)
        .px(SIDE)
        .pb(SIDE)
        .child(group.mb(12.0))
        .child(col().w_full().gap(24.0).children(lines));
    let all = col()
        .key("widgets")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all);
    col().w_full().child(top).child(all)
}

/// A card as it is now, what it is for, and a button that adds or removes it.
fn choice(widget: Widget, window: &Window, look: &Look) -> El {
    let wide = (WIDE - 2.0 * SIDE - (ACROSS - 1) as f32 * BETWEEN) / ACROSS as f32;
    let inside = match widget {
        Widget::Note if window.note.text.is_empty() => body(widget.about(), look.mut_).wrap(),
        // A long note ends where the card does.
        Widget::Note => col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .clip_rounded(0.0)
            .child(body(window.note.text.clone(), look.ink).wrap()),
        Widget::Now | Widget::Changes | Widget::ToDo | Widget::Context | Widget::Spend | Widget::Commits => {
            cards::inside(
                widget,
                widget.sizes().first().copied().unwrap_or(Size::Half),
                wide - 2.0 * panel::SPACE,
                window,
                look,
            )
        }
    };
    let face = panel::face(widget, None, inside, window, look)
        .key(format!("sample-{}", widget.name()))
        .w_full()
        .h(HIGH);
    let name = widget.name();
    let button = if window.board.has(widget) {
        quiet_button("", "Remove", look)
            .key(format!("remove-{name}"))
            .label(format!("Remove {name}"))
            .on_press(move |window: &mut Window, tx: &mut Tx| window.arrange(|board| board.remove(widget), tx))
    } else {
        raised_button("", "Add", look)
            .key(format!("add-{name}"))
            .label(format!("Add {name}"))
            .on_press(move |window: &mut Window, tx: &mut Tx| window.arrange(|board| board.add(widget), tx))
    };
    let about = text(widget.about())
        .font(SMALL)
        .color(look.mut_)
        .wrap()
        .grow(1.0)
        .min_w(0.0);
    let below = row().w_full().gap(8.0).center_y().child(about).child(button);
    col().w(wide).gap(8.0).child(face).child(below)
}
