//! The menus: one at a time, above or below the control that opens it.

use rune::{Align, Anim, Curve, Easing, El, Icon, ScrollSpec, Side, Transition, Tx, Vec2, col, el, icon, row, text};

use ez_protocol::PermissionMode;

use crate::board::Widget;
use crate::connect::NoModels;
use crate::look::{BODY, Look, SMALL};
use crate::parts::{ICON, body, runs};
use crate::session::Run;
use crate::signal::{About, Signal, signal};
use crate::window::Window;
use crate::{commit, effort, icons, panel, words};

/// A menu that can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// What the session may do.
    Mode,
    /// Which model it talks to.
    Model,
    /// How hard the model thinks.
    Effort,
    /// Where a new session works.
    Project,
    /// Whose sessions the list shows.
    Only,
    /// What can be done with the changes.
    Commit,
    /// What can be done with a card of the panel.
    Card(Widget),
}

/// How a menu opens: fast at first, then slower.
const OUT: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);
/// The space between a control and its menu.
const GAP: f32 = 4.0;

impl Menu {
    /// The key of the control that opens it.
    pub const fn opener(self) -> &'static str {
        match self {
            Self::Mode => "mode",
            Self::Model => "model",
            Self::Effort => "effort",
            Self::Project => "project",
            Self::Only => "projects",
            Self::Commit => "commit",
            Self::Card(widget) => panel::opener(widget),
        }
    }
}

/// What choosing in a menu does.
impl Window {
    pub(crate) fn set_mode(&mut self, mode: PermissionMode) {
        self.menu = None;
        self.choices.mode = mode;
        self.tell_mode(mode);
    }

    pub(crate) fn pick_model(&mut self, at: usize) {
        self.menu = None;
        if let Some(offer) = self.offers.get(at).cloned() {
            self.choose_model(offer);
        }
    }

    fn pick_project(&mut self, at: usize) {
        self.menu = None;
        self.project = self.projects.get(at).cloned();
    }

    fn show_only(&mut self, name: Option<String>) {
        self.menu = None;
        self.only = name;
    }
}

/// The menu that is open, to lie over the whole window.
pub fn open(window: &Window, look: &Look) -> Option<El> {
    let menu = window.menu?;
    let all = match menu {
        Menu::Mode => modes(window, look),
        Menu::Model => models(window, look),
        Menu::Effort => effort::panel(window, look),
        Menu::Project => projects(window, look),
        Menu::Only => only(window, look),
        Menu::Commit => commit::menu(window, look),
        Menu::Card(widget) => panel::menu(widget, window, look),
    };
    let (side, align, corner) = match menu {
        Menu::Mode | Menu::Project => (Side::Top, Align::Start, Vec2::new(0.0, 1.0)),
        Menu::Model | Menu::Effort => (Side::Top, Align::End, Vec2::new(1.0, 1.0)),
        Menu::Only | Menu::Commit | Menu::Card(_) => (Side::Bottom, Align::End, Vec2::new(1.0, 0.0)),
    };
    let [near, far] = look.floats();
    let opens = Transition::scale_anchor(0.97, corner).combined(Transition::opacity());
    let all = all
        .key("menu")
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring())
        .anchored_fit(menu.opener(), side, align, GAP)
        .modal(true, |window: &mut Window| window.menu = None)
        .focus_return(menu.opener())
        .transition(opens)
        .transition_motion(Curve::tween(0.15, OUT), Anim::INSTANT);
    Some(all)
}

pub fn list(name: &'static str, wide: f32) -> El {
    col().role("menu").label(name).min_w(wide).padding(4.0).focus_group()
}

/// The small words over a part of a menu.
pub fn heading(words: &str, look: &Look) -> El {
    let name = text(words.to_owned()).font(SMALL).color(look.mut_);
    row().pt(8.0).px(8.0).pb(4.0).child(name)
}

pub fn line(look: &Look) -> El {
    el().h(1.0).mx(8.0).my(4.0).fill(look.hair)
}

/// One line of a menu. `chosen` is known where only one of them can be.
pub fn item(key: String, name: &str, below: Option<&str>, chosen: Option<bool>, look: &Look) -> El {
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(name.to_owned()).font(BODY).color(look.ink).truncate());
    let words = match below {
        Some(below) => words.child(text(below.to_owned()).font(SMALL).color(look.mut_).truncate()),
        None => words,
    };
    let label = below.map_or_else(|| name.to_owned(), |below| format!("{name}, {below}"));
    let all = row()
        .key(key)
        .label(label)
        .focusable(true)
        .w_full()
        .min_h(32.0)
        .py(4.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill);
    match chosen {
        Some(chosen) => all.role("menuitemradio").checked(chosen).child(words),
        None => all.role("menuitem").child(words),
    }
}

/// An item with a sign before its words.
pub fn signed(sign: &'static Icon, item: El, look: &Look) -> El {
    row().w_full().child(item.pl(32.0)).child(
        row()
            .absolute(8.0, 0.0)
            .h_full()
            .center_y()
            .child(icon(sign, ICON).color(look.mut_)),
    )
}

fn check(look: &Look) -> El {
    icon(&icons::CHECK, ICON).color(look.mut_)
}

fn with_check(item: El, chosen: bool, look: &Look) -> El {
    if chosen { item.child(check(look)) } else { item }
}

const MODES: [PermissionMode; 5] = [
    PermissionMode::Plan,
    PermissionMode::Ask,
    PermissionMode::Build,
    PermissionMode::Auto,
    PermissionMode::Bypass,
];

fn modes(window: &Window, look: &Look) -> El {
    MODES.into_iter().fold(
        list("What it may do", 240.0).child(heading("What it may do", look)),
        |all, mode| {
            let (name, about) = words::mode(mode);
            let chosen = window.choices.mode == mode;
            let one = item(format!("mode-{name}"), name, Some(about), Some(chosen), look);
            all.child(with_check(one, chosen, look).on_press(move |window: &mut Window| window.set_mode(mode)))
        },
    )
}

fn models(window: &Window, look: &Look) -> El {
    if window.offers.is_empty() {
        return no_models(window, look);
    }
    let all = list("Model", 264.0).max_h(420.0).child(heading("Model", look));
    let lines = window
        .offers
        .iter()
        .enumerate()
        .fold(col().w_full(), |all, (at, offer)| {
            let one = item(
                format!("model-{at}"),
                &offer.name,
                Some(&offer.provider),
                Some(offer.chosen),
                look,
            );
            let most = offer
                .most
                .map_or_else(String::new, |level| format!("up to {}", words::effort(level).0));
            let slot = row().size(16.0, 16.0).center();
            let slot = if offer.chosen { slot.child(check(look)) } else { slot };
            let one = one.child(text(most).font(SMALL).color(look.mut_)).child(slot);
            all.child(one.on_press(move |window: &mut Window| window.pick_model(at)))
        });
    all.child(
        col()
            .key("models")
            .w_full()
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(lines),
    )
    .child(line(look))
    .child(connect(look))
}

/// The menu while there is nothing to choose, and what helps.
fn no_models(window: &Window, look: &Look) -> El {
    let all = list("Model", 280.0).w(280.0).child(heading("Model", look));
    let says = |words: &str| {
        let words = body(words, look.mut_).w_full().wrap();
        row().w_full().pt(4.0).px(8.0).pb(8.0).child(words)
    };
    let again = |name: &str| {
        let one = item("look-again".to_owned(), name, None, None, look);
        let one = one.on_press(|window: &mut Window| window.look_again());
        signed(&icons::RELOAD, one, look)
    };
    let all = match &window.connect.none {
        NoModels::Loading => {
            let sent = signal(Signal::Sent(window.moment()), About::Connection, 40, 32.0, look);
            let sent = row().w_full().pt(8.0).px(8.0).pb(4.0).child(sent);
            return all.child(sent).child(says("Loading the models\u{2026}"));
        }
        NoModels::NotLoaded(why) => all
            .child(says(&format!("The list could not be loaded: {why}.")))
            .child(line(look))
            .child(again("Try again")),
        NoModels::NoneHere(name) => {
            let words = format!("{name} is running, but it has no models yet. Get one in a terminal:");
            let get = [
                Run::Code("ollama pull".to_owned()),
                Run::Plain(" and the name of a model".to_owned()),
            ];
            let get = runs(&get, BODY, look).color(look.mut_).w_full();
            all.child(says(&words))
                .child(row().w_full().px(8.0).pb(8.0).child(get))
                .child(line(look))
                .child(again("Look again"))
        }
        NoModels::NoProvider => all
            .child(says(
                "Connect a provider to pick a model. Its key stays on this computer.",
            ))
            .child(line(look)),
    };
    all.child(connect(look))
}

fn connect(look: &Look) -> El {
    let one = item("connect".to_owned(), "Connect a provider\u{2026}", None, None, look);
    signed(
        &icons::PLUG,
        one.on_press(|window: &mut Window| window.open_providers()),
        look,
    )
}

fn projects(window: &Window, look: &Look) -> El {
    let all = list("Project", 240.0).child(heading("Project", look));
    let all = window.projects.iter().enumerate().fold(all, |all, (at, folder)| {
        let chosen = window.project.as_ref() == Some(folder);
        let one = item(
            format!("project-{at}"),
            &words::folder(folder),
            None,
            Some(chosen),
            look,
        );
        all.child(with_check(one, chosen, look).on_press(move |window: &mut Window| window.pick_project(at)))
    });
    all.child(line(look)).child(another(look))
}

fn only(window: &Window, look: &Look) -> El {
    let every = item(
        "only-all".to_owned(),
        "All projects",
        None,
        Some(window.only.is_none()),
        look,
    );
    let every = with_check(every, window.only.is_none(), look).on_press(|window: &mut Window| window.show_only(None));
    let all = list("Projects", 240.0).child(signed(&icons::FOLDER, every, look));
    let all = window.projects.iter().enumerate().fold(all, |all, (at, folder)| {
        let name = words::folder(folder);
        let chosen = window.only.as_deref() == Some(name.as_str());
        let one = with_check(
            item(format!("only-{at}"), &name, None, Some(chosen), look),
            chosen,
            look,
        );
        let one = one.on_press(move |window: &mut Window| window.show_only(Some(name.clone())));
        all.child(signed(&icons::FOLDER, one, look))
    });
    all.child(line(look)).child(another(look))
}

/// Works in a folder that is not in the list yet.
fn another(look: &Look) -> El {
    let one = item("open-folder".to_owned(), "Open a folder\u{2026}", None, None, look);
    let one = one.on_press(|window: &mut Window, tx: &mut Tx| window.open_folder(tx));
    signed(&icons::PLUS, one, look)
}
