//! The panel beside the conversation: a board of cards on the desk.

use rune::{Anim, Curve, El, Icon, ScrollSpec, Tx, col, icon, row, text};

use crate::board::{Board, Size, Widget};
use crate::conversation::SPRING;
use crate::files::files;
use crate::look::{Look, SMALL_MEDIUM, lies};
use crate::menu::{Menu, item, line, list, signed};
use crate::parts::{ICON, body, icon_button, later, segment, segments};
use crate::review::review;
use crate::window::Window;
use crate::{cards, icons, pictures, widgets};

/// The width of the board.
const WIDE: f32 = 344.0;
/// The width of a view with more to read.
const READING: f32 = 440.0;
/// The space between two cards.
const GAP: f32 = 8.0;
/// The space at the sides of a card and at its foot.
pub const SPACE: f32 = 16.0;
/// The height of a half card.
const HALF: f32 = 144.0;
/// The height of the card that says what happens now.
const NOW: f32 = 96.0;
/// How long a card takes to its new place, in seconds.
const GLIDE: f32 = 0.4;

/// What the panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The board of cards.
    Widgets,
    /// What changed in each file.
    Changes,
    /// The files of the project.
    Files,
}

impl View {
    const fn face(self) -> (&'static Icon, &'static str) {
        match self {
            Self::Widgets => (&icons::GRID, "Widgets"),
            Self::Changes => (&icons::DIFF, "Changes"),
            Self::Files => (&icons::FOLDER, "Files"),
        }
    }
}

impl Window {
    /// Whether the panel shows: as you said, or else beside a session wherever there is room.
    pub(crate) fn shows_panel(&self) -> bool {
        self.panel.unwrap_or(self.shown.is_some() && self.roomy.get())
    }

    pub(crate) fn turn_panel(&mut self) {
        self.panel = Some(!self.shows_panel());
        self.look_up_view();
    }

    /// Changes the board, and keeps it for the next start.
    pub(crate) fn arrange(&mut self, change: impl FnOnce(&mut Board), tx: &mut Tx) {
        self.menu = None;
        change(&mut self.board);
        let Some(look) = &self.kept else { return };
        if let Err(error) = self.board.write(&Board::file(look)) {
            self.say(format!("The cards could not be kept: {error}"), true, tx);
        }
    }
}

/// The whole panel. Without a place of its own it lies over the conversation.
pub fn panel(window: &Window, roomy: bool, side: &Look, look: &Look) -> El {
    let all = col()
        .key("panel")
        .role("complementary")
        .label("Side panel")
        .gap(GAP)
        .h_full()
        .child(bar(window, side));
    let wide = match window.view {
        View::Changes | View::Files if roomy => READING,
        View::Widgets | View::Changes | View::Files => WIDE,
    };
    let all = all.child(match window.view {
        View::Widgets => board(window, look),
        View::Changes => review(window, wide, look),
        View::Files => files(window, look),
    });
    if roomy {
        return all.w(wide);
    }
    let [near, far] = side.floats();
    all.pin(None, Some(0.0), Some(0.0), Some(0.0))
        .w(wide + 2.0 * GAP)
        .padding(GAP)
        .fill(side.side)
        .box_shadow(far)
        .box_shadow(near)
}

fn bar(window: &Window, look: &Look) -> El {
    let tabs = row()
        .role("tablist")
        .label("Side panel")
        .focus_group()
        .gap(2.0)
        .grow(1.0);
    // Nothing stands behind these two yet, so only the sample has them.
    let soon = |sign, name| {
        let one = icon_button(name, sign, name, look.mut_, look).w(32.0).role("tab");
        window.whole.then(|| one.on_press(later))
    };
    let tabs = tabs
        .children([View::Widgets, View::Changes].map(|view| tab(view, window.view == view, look)))
        .children(soon(&icons::GLOBE, "Preview"))
        .child(tab(View::Files, window.view == View::Files, look))
        .children(soon(&icons::TERM, "Terminal"));
    let all = row().h(40.0).px(4.0).gap(8.0).center_y();
    if window.view != View::Widgets {
        return all.child(tabs);
    }
    let add = icon_button("add-widget", &icons::PLUS, "Add a widget", look.mut_, look);
    all.child(tabs)
        .child(add.on_press(|window: &mut Window| window.open_widgets()))
}

fn tab(view: View, chosen: bool, look: &Look) -> El {
    let (sign, name) = view.face();
    let one = if chosen {
        row()
            .key(format!("tab-{name}"))
            .label(name)
            .focusable(true)
            .h(28.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(look.corner(8.0))
            .fill(look.bg)
            .box_shadow(lies())
            .box_shadow(look.ring())
            .child(icon(sign, ICON).color(look.ink))
            .child(body(name, look.ink))
    } else {
        icon_button("", sign, name, look.mut_, look)
            .key(format!("tab-{name}"))
            .w(32.0)
    };
    one.role("tab")
        .a11y_selected(chosen)
        .on_press(move |window: &mut Window| window.turn_panel_to(view))
}

fn board(window: &Window, look: &Look) -> El {
    let lines = window.board.lines().into_iter();
    let all = lines.fold(col().w_full().gap(GAP).padding(1.0), |all, cards| {
        let line = row().w_full().gap(GAP);
        all.child(cards.into_iter().fold(line, |line, (widget, size)| {
            line.child(card(widget, size, window, look))
        }))
    });
    let all = widgets::custom_cards(window, look).into_iter().fold(all, El::child);
    col()
        .key("board")
        .mx(-1.0)
        .my(-1.0)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all)
}

const fn sign(widget: Widget) -> &'static Icon {
    match widget {
        Widget::Now => &icons::BOLT,
        Widget::Changes => &icons::DIFF,
        Widget::ToDo => &icons::LIST,
        Widget::Context => &icons::QUEUE,
        Widget::Spend => &icons::COIN,
        Widget::Commits => &icons::COMMIT,
        Widget::Note => &icons::NOTE,
    }
}

/// The key of the control that opens the menu of a card.
pub const fn opener(widget: Widget) -> &'static str {
    match widget {
        Widget::Now => "more-now",
        Widget::Changes => "more-changes",
        Widget::ToDo => "more-to-do",
        Widget::Context => "more-context",
        Widget::Spend => "more-spend",
        Widget::Commits => "more-commits",
        Widget::Note => "more-note",
    }
}

/// A card with its name and what stands inside, without anything to do.
pub fn face(widget: Widget, aside: Option<El>, inside: El, window: &Window, look: &Look) -> El {
    let name = text(widget.name()).font(SMALL_MEDIUM).color(look.mut_);
    let top = row()
        .w_full()
        .h(40.0)
        .gap(8.0)
        .center_y()
        .child(icon(sign(widget), ICON).color(look.mut_))
        .child(name.role("heading").truncate().grow(1.0));
    let words = col()
        .w_full()
        .grow(1.0)
        .px(SPACE)
        .pb(SPACE)
        .child(top.children(aside))
        .child(inside);
    let all = col()
        .role("region")
        .label(widget.name())
        .radius(look.corner(12.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring());
    if widget == Widget::Now && window.works() {
        pictures::lit(all, [WIDE, NOW], look).child(words)
    } else {
        all.child(words)
    }
}

fn card(widget: Widget, size: Size, window: &Window, look: &Look) -> El {
    let open = window.menu == Some(Menu::Card(widget));
    let aside = cards::aside(widget, window, look).filter(|_| size != Size::Half);
    let aside = aside.map(|aside| aside.group_opacity(if open { 0.0 } else { 1.0 }, 0.0));
    let more = icon_button(opener(widget), &icons::DOTS, "", look.mut_, look)
        .label(format!("{} options", widget.name()))
        .size(24.0, 24.0)
        .radius(look.corner(6.0))
        .fill(if open { look.fill2 } else { look.bg })
        .expanded(open)
        .has_popup(rune::HasPopup::Menu)
        .group_opacity(if open { 1.0 } else { 0.0 }, 1.0)
        .pin(None, Some(8.0), Some(8.0), None)
        .on_press(move |window: &mut Window| window.open_menu(Menu::Card(widget)));
    let wide = match size {
        Size::Half => (WIDE - GAP) / 2.0,
        Size::Wide | Size::Full => WIDE,
    };
    let inside = cards::inside(widget, size, wide - 2.0 * SPACE, window, look);
    let all = face(widget, aside, inside, window, look)
        .key(format!("card-{}", widget.name()))
        .hover_group()
        .child(more);
    let glides = Curve::tween(GLIDE, SPRING);
    match size {
        Size::Half => all.w(wide).h(HALF),
        Size::Wide | Size::Full => all.w_full(),
    }
    .reflow_motion(Anim::from(glides))
}

/// What can be done with a card.
pub fn menu(widget: Widget, window: &Window, look: &Look) -> El {
    let all = list(
        widget.name(),
        if window.board.size(widget) == Size::Half {
            200.0
        } else {
            240.0
        },
    );
    let all = if widget.sizes().len() > 1 {
        let sizes = widget.sizes().iter().fold(segments("Size", look), |all, size| {
            let one = segment(size.name(), window.board.size(widget) == *size, look)
                .key(format!("size-{}", size.name()))
                .grow(1.0);
            let size = *size;
            all.child(one.on_press(move |window: &mut Window, tx: &mut Tx| {
                window.arrange(|board| board.resize(widget, size), tx);
            }))
        });
        all.child(sizes.mx(4.0).my(4.0))
    } else {
        all
    };
    let up = item("card-up".to_owned(), "Move up", None, None, look)
        .on_press(move |window: &mut Window, tx: &mut Tx| window.arrange(|board| board.raise(widget), tx));
    let down = item("card-down".to_owned(), "Move down", None, None, look)
        .on_press(move |window: &mut Window, tx: &mut Tx| window.arrange(|board| board.lower(widget), tx));
    let all = all
        .child(signed(&icons::UP, up, look))
        .child(signed(&icons::DOWN_ARROW, down, look));
    let remove = item("card-remove".to_owned(), "Remove", None, None, look)
        .on_press(move |window: &mut Window, tx: &mut Tx| window.arrange(|board| board.remove(widget), tx));
    all.child(line(look)).child(signed(&icons::CLOSE, remove, look))
}
