//! The sheet from which cards are put on the side panel, plus live `ez-widgets` manifest cards.

use std::io;
use std::path::{Path, PathBuf};

use ez_protocol::{
    UiAction, WidgetCardRow, WidgetPart, WidgetScope, WidgetSignals, WidgetTone, WidgetsAsk, WidgetsNews,
};
use rune::{Color, El, ScrollSpec, Tx, col, el, icon, row, text};

use crate::board::{Size, Widget};
use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_MEDIUM, SMALL_NUMBER, head, lies};
use crate::over::Over;
use crate::parts::{ICON, body, icon_button, quiet_button, raised_button};
use crate::session::Kind;
use crate::window::Window;
use crate::{cards, icons, panel};

/// The width of the sheet, and the space at its sides.
pub const WIDE: f32 = 800.0;
const SIDE: f32 = 24.0;
/// How many cards stand side by side, the space between them, and how high they are.
const ACROSS: usize = 3;
const BETWEEN: f32 = 16.0;
const HIGH: f32 = 184.0;

/// Live widget manifest and auto-selection state received from `ez-server` (`ez-widgets`).
#[derive(Debug, Default)]
pub struct WidgetsState {
    /// Built-in widget ids selected by `ez_widgets::select_widgets`.
    pub selected_builtins: Vec<String>,
    /// Custom widget manifests discovered in user and project widget folders.
    pub custom: Vec<WidgetCardRow>,
    /// Non-pinned widget slugs dismissed by the user.
    pub dismissed: Vec<String>,
    /// Non-fatal errors reading malformed widget manifests.
    pub problems: Vec<String>,
}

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

    /// Opens the Widgets sheet and requests live widget manifests from `ez-server`.
    pub(crate) fn open_widgets(&mut self) {
        self.menu = None;
        self.over = Some(Over::Widgets);
        self.request_widgets();
    }

    /// Asks `ez-server` to load `ez-widgets` manifests and auto-select cards for the active session.
    pub(crate) fn request_widgets(&self) {
        let signals = self.widget_signals();
        let dismissed = self.views.widgets.dismissed.clone();
        self.act(UiAction::Widgets(
            self.active_folder(),
            WidgetsAsk::Load { signals, dismissed },
        ));
    }

    /// Applies incoming `UiUpdate::Widgets` news from `ez-server`.
    pub(crate) fn hear_widgets(&mut self, news: WidgetsNews) {
        let WidgetsNews::Loaded {
            selected_builtins,
            custom,
            problems,
        } = news;
        self.views.widgets.selected_builtins = selected_builtins;
        self.views.widgets.custom = custom;
        self.views.widgets.problems = problems;
    }

    /// Dismisses a custom widget card and refreshes selection from `ez-server`.
    pub(crate) fn dismiss_custom_widget(&mut self, slug: &str) {
        if !self.views.widgets.dismissed.iter().any(|item| item == slug) {
            self.views.widgets.dismissed.push(slug.to_owned());
        }
        if let Some(card) = self.views.widgets.custom.iter_mut().find(|card| card.slug == slug) {
            card.selected = false;
        }
        self.request_widgets();
    }

    /// Restores a previously dismissed custom widget card and refreshes selection from `ez-server`.
    pub(crate) fn restore_custom_widget(&mut self, slug: &str) {
        self.views.widgets.dismissed.retain(|item| item != slug);
        if let Some(card) = self.views.widgets.custom.iter_mut().find(|card| card.slug == slug) {
            card.selected = true;
        }
        self.request_widgets();
    }

    fn widget_signals(&self) -> WidgetSignals {
        let tests_ran = self.tale.talk.iter().any(|part| match part {
            crate::session::Part::Steps { steps, .. } => steps
                .iter()
                .any(|step| step.kind == Kind::Command && step.what.to_ascii_lowercase().contains("test")),
            _ => false,
        });
        WidgetSignals {
            has_changes: !self.changed().is_empty(),
            has_plan: !self.tale.facts.todo.is_empty() || self.tale.open_plan().is_some(),
            tests_ran,
            has_local_server: false,
            has_pull_request: false,
            has_active_crew: !self.views.crew.members.is_empty(),
        }
    }
}

/// Renders all selected custom `ez-widgets` cards for the side panel board.
pub fn custom_cards(window: &Window, look: &Look) -> Vec<El> {
    window
        .views
        .widgets
        .custom
        .iter()
        .filter(|card| card.selected)
        .map(|card| custom_card(card, look))
        .collect()
}

fn custom_card(card: &WidgetCardRow, look: &Look) -> El {
    let slug = card.slug.clone();
    let dismiss = icon_button("", &icons::CLOSE, "", look.mut_, look)
        .key(format!("dismiss-widget-{}", card.slug))
        .label(format!("Remove {}", card.name))
        .size(24.0, 24.0)
        .on_press(move |w: &mut Window| w.dismiss_custom_widget(&slug));
    let top = row()
        .w_full()
        .h(40.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::GRID, ICON).color(look.mut_))
        .child(
            text(card.name.clone())
                .font(SMALL_MEDIUM)
                .color(look.mut_)
                .role("heading")
                .truncate()
                .grow(1.0),
        )
        .child(dismiss);
    let inside = render_parts(card, look);
    col()
        .key(format!("custom-card-{}", card.slug))
        .role("region")
        .label(card.name.clone())
        .w_full()
        .radius(look.corner(12.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .px(panel::SPACE)
        .pb(panel::SPACE)
        .child(top)
        .child(inside)
}

fn render_parts(card: &WidgetCardRow, look: &Look) -> El {
    if card.parts.is_empty() {
        return body(card.about.clone(), look.mut_).wrap();
    }
    let mut stack = col().w_full().gap(6.0);
    for part in &card.parts {
        stack = stack.child(render_part(part, look));
    }
    stack
}

fn render_part(part: &WidgetPart, look: &Look) -> El {
    match part {
        WidgetPart::Title { text: words, tone } => text(words.clone())
            .font(head(24.0, 500.0, 28.0, -0.5))
            .color(tone_color(*tone, look)),
        WidgetPart::Bar {
            label,
            done,
            total,
            percent,
        } => {
            let frac = f32::from(*percent) / 100.0;
            let bar = el()
                .w_full()
                .h(6.0)
                .radius(3.0)
                .fill(look.fill2)
                .child(el().w_frac(frac).h(6.0).radius(3.0).fill(look.acc));
            col()
                .w_full()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(text(label.clone()).font(SMALL).color(look.ink).grow(1.0).truncate())
                        .child(text(format!("{done} / {total}")).font(SMALL_NUMBER).color(look.mut_)),
                )
                .child(bar)
        }
        WidgetPart::Row { label, value, tone } => row()
            .w_full()
            .gap(8.0)
            .child(text(label.clone()).font(BODY).color(look.ink).grow(1.0).truncate())
            .child(text(value.clone()).font(SMALL_NUMBER).color(tone_color(*tone, look))),
        WidgetPart::Series { points, unit } => {
            let suffix = unit.as_deref().map_or(String::new(), |u| format!(" {u}"));
            let joined = if points.is_empty() {
                "No data".to_owned()
            } else {
                format!("{}{suffix}", points.join(", "))
            };
            text(joined).font(SMALL_NUMBER).color(look.mut_).wrap()
        }
        WidgetPart::Button { label, .. } => text(label.clone()).font(SMALL_MEDIUM).color(look.acc),
    }
}

fn tone_color(tone: WidgetTone, look: &Look) -> Color {
    match tone {
        WidgetTone::Ink => look.ink,
        WidgetTone::Muted => look.mut_,
        WidgetTone::Accent => look.acc,
        WidgetTone::Good => look.ink,
        WidgetTone::Bad => look.acc,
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
    let mut all = col()
        .w_full()
        .pt(8.0)
        .px(SIDE)
        .pb(SIDE)
        .child(group.mb(12.0))
        .child(col().w_full().gap(24.0).children(lines));
    if !window.views.widgets.custom.is_empty() || !window.views.widgets.problems.is_empty() {
        all = all.child(custom_gallery(window, look));
    }
    let all = col()
        .key("widgets")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all);
    col().w_full().child(top).child(all)
}

fn custom_gallery(window: &Window, look: &Look) -> El {
    let heading = text("Custom").font(MEDIUM).color(look.ink).role("heading");
    let mut box_el = col().w_full().pt(24.0).gap(10.0).child(heading);
    for problem in &window.views.widgets.problems {
        box_el = box_el.child(text(problem.clone()).font(SMALL).color(look.acc).wrap());
    }
    for card in &window.views.widgets.custom {
        let scope = match card.place {
            WidgetScope::Pinned => "Pinned",
            WidgetScope::Project => "This project",
            WidgetScope::Session => "Session",
        };
        let slug = card.slug.clone();
        let btn = if card.selected {
            quiet_button("", "Remove", look)
                .key(format!("remove-custom-{}", card.slug))
                .label(format!("Remove {}", card.name))
                .on_press(move |w: &mut Window| w.dismiss_custom_widget(&slug))
        } else {
            raised_button("", "Add", look)
                .key(format!("add-custom-{}", card.slug))
                .label(format!("Add {}", card.name))
                .on_press(move |w: &mut Window| w.restore_custom_widget(&slug))
        };
        box_el = box_el.child(
            row()
                .key(format!("gallery-custom-{}", card.slug))
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .center_y()
                .radius(look.corner(10.0))
                .fill(look.fill)
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(text(card.name.clone()).font(MEDIUM).color(look.ink))
                        .child(text(card.about.clone()).font(BODY).color(look.mut_).wrap())
                        .child(text(format!("{} · {scope}", card.slug)).font(SMALL).color(look.mut_)),
                )
                .child(btn),
        );
    }
    box_el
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
