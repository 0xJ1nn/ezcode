//! Search: every session and every command by its name, from the keyboard.

use rune::{El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, text, text_input};

use crate::background::TEXTURES;
use crate::icons;
use crate::look::{BODY, Look, SMALL, Theme};
use crate::over::Over;
use crate::parts::{ICON, body, keys};
use crate::session::Row;
use crate::sidebar::mark;
use crate::style::{Behind, Style};
use crate::window::Window;

/// How wide the sheet is, and how high its results can be.
pub const WIDE: f32 = 560.0;
const HIGH: f32 = 392.0;

/// What is searched for, and which result is marked.
#[derive(Debug, Default)]
pub struct Find {
    /// What is typed.
    typed: TextEdit,
    /// The marked result, and the words it was marked for. Other words begin at the first result.
    marked: (usize, String),
}

impl Find {
    fn at(&self) -> usize {
        let (at, words) = &self.marked;
        if *words == self.typed.text { *at } else { 0 }
    }

    fn mark(&mut self, at: usize) {
        self.marked = (at, self.typed.text.clone());
    }
}

/// Something the window can do by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    New,
    Providers,
    Appearance,
    Widgets,
    Side,
    Theme(Theme),
    Behind(Behind),
}

/// One result.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Hit {
    Session(String),
    Command(Command),
}

impl Command {
    fn all() -> impl Iterator<Item = Self> {
        let behind = std::iter::once(Behind::Nothing).chain(TEXTURES.map(Behind::Light));
        [Self::New, Self::Providers, Self::Appearance, Self::Widgets, Self::Side]
            .into_iter()
            .chain(Theme::ALL.map(Self::Theme))
            .chain(behind.map(Self::Behind))
    }

    fn name(self) -> String {
        match self {
            Self::New => "New session".to_owned(),
            Self::Providers => "Providers".to_owned(),
            Self::Appearance => "Appearance".to_owned(),
            Self::Widgets => "Add a widget".to_owned(),
            Self::Side => "Hide or show the sidebar".to_owned(),
            Self::Theme(theme) => format!("Theme: {}", theme.name()),
            Self::Behind(behind) => format!("Background: {}", behind.name()),
        }
    }

    fn sign(self) -> &'static Icon {
        match self {
            Self::New => &icons::PLUS,
            Self::Providers => &icons::PLUG,
            Self::Widgets => &icons::GRID,
            Self::Side => &icons::SIDE_LEFT,
            Self::Appearance | Self::Theme(_) | Self::Behind(_) => &icons::LOOK,
        }
    }

    fn keys(self) -> Option<String> {
        match self {
            Self::New => Some(keys('N')),
            Self::Side => Some(keys('B')),
            Self::Providers | Self::Appearance | Self::Widgets | Self::Theme(_) | Self::Behind(_) => None,
        }
    }
}

/// What the words find: sessions by their name or their project, then commands.
fn hits(window: &Window) -> Vec<Hit> {
    let words = window.find.typed.text.trim().to_lowercase();
    let has = |name: &str| name.to_lowercase().contains(&words);
    let sessions = window
        .sessions
        .iter()
        .filter(|row| has(&row.title) || has(&row.project));
    let commands = Command::all().filter(|command| has(&command.name()));
    sessions
        .map(|row| Hit::Session(row.id.clone()))
        .chain(commands.map(Hit::Command))
        .collect()
}

/// The whole sheet.
pub fn sheet(window: &Window, look: &Look) -> El {
    let field = text_input(&window.find.typed, BODY)
        .key("find")
        .label("Search")
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .placeholder("Search sessions and commands\u{2026}", look.mut_)
        .grow(1.0)
        .min_w(0.0)
        .autofocus()
        .on_edit(|window: &mut Window| &mut window.find.typed)
        .on_key_preview(|window: &mut Window, key, tx: &mut Tx| window.find_key(key, tx));
    let top = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::FIND, ICON).color(look.mut_))
        .child(field)
        .child(text("esc").font(SMALL).color(look.mut_))
        .child(el().absolute(0.0, 48.0).w(WIDE).h(1.0).fill(look.hair));
    let hits = hits(window);
    let results = if hits.is_empty() {
        let none = body("Nothing found. Try a shorter word.", look.mut_);
        col().w_full().padding(4.0).child(row().padding(16.0).child(none))
    } else {
        results(&hits, window, look)
    };
    col().w_full().child(top).child(
        col()
            .key("results")
            .w_full()
            .shrink()
            .min_h(0.0)
            .max_h(HIGH)
            .scroll(ScrollSpec::default())
            .child(results),
    )
}

fn results(hits: &[Hit], window: &Window, look: &Look) -> El {
    let mut all = col().w_full().padding(4.0).role("listbox").label("Results");
    let mut above = "";
    for (at, hit) in hits.iter().enumerate() {
        let (group, one) = match hit {
            Hit::Session(id) => {
                let Some(session) = window.sessions.iter().find(|row| row.id == *id) else {
                    continue;
                };
                ("Sessions", session_line(session, window, look))
            }
            Hit::Command(command) => ("Commands", command_line(*command, look)),
        };
        if group != above {
            above = group;
            let name = text(group).font(SMALL).color(look.mut_).role("heading");
            all = all.child(row().pt(8.0).px(12.0).pb(4.0).child(name));
        }
        let hit = hit.clone();
        let one = one
            .key(result(at))
            .role("option")
            .a11y_selected(at == window.find.at())
            .w_full()
            .h(36.0)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(look.corner(12.0))
            .hover_fill(look.fill)
            .on_press(move |window: &mut Window, tx: &mut Tx| window.follow(&hit, tx));
        all = all.child(if at == window.find.at() {
            one.fill(look.fill)
        } else {
            one
        });
    }
    all
}

fn result(at: usize) -> String {
    format!("result-{at}")
}

fn session_line(session: &Row, window: &Window, look: &Look) -> El {
    row()
        .label(format!("{}, {}", session.title, session.project))
        .child(mark(session.standing, window.tick, look))
        .child(body(session.title.clone(), look.ink).truncate().grow(1.0))
        .child(text(session.project.clone()).font(SMALL).color(look.mut_))
}

fn command_line(command: Command, look: &Look) -> El {
    let line = row()
        .label(command.name())
        .child(icon(command.sign(), ICON).color(look.mut_))
        .child(body(command.name(), look.ink).truncate().grow(1.0));
    match command.keys() {
        Some(keys) => line.child(text(keys).font(SMALL).color(look.mut_)),
        None => line,
    }
}

impl Window {
    /// Opens the search, or closes it when it is open.
    pub(crate) fn open_find(&mut self) {
        self.menu = None;
        self.find = Find::default();
        self.over = (self.over != Some(Over::Find)).then_some(Over::Find);
    }

    /// The keys that go through the results while you type.
    fn find_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let hits = hits(self);
        let (at, count) = (self.find.at(), hits.len().max(1));
        if key.is_command('k') {
            self.over = None;
            return true;
        }
        match key.key {
            Key::Down => self.find.mark((at + 1) % count),
            Key::Up => self.find.mark((at + count - 1) % count),
            Key::Enter => {
                if let Some(hit) = hits.get(at) {
                    self.follow(hit, tx);
                }
                return true;
            }
            Key::Escape => {
                self.over = None;
                return true;
            }
            _ => return false,
        }
        tx.scroll_into_view(result(self.find.at()));
        true
    }

    /// Goes to a session, or does what a command says. A new look leaves the search open, to try the next one.
    fn follow(&mut self, hit: &Hit, tx: &mut Tx) {
        match hit {
            Hit::Session(id) => {
                self.over = None;
                self.show(id, tx);
            }
            Hit::Command(Command::New) => {
                self.over = None;
                self.new_session(tx);
            }
            Hit::Command(Command::Side) => {
                self.over = None;
                self.side = !self.side;
            }
            Hit::Command(Command::Providers) => self.open_providers(),
            Hit::Command(Command::Appearance) => self.open_appearance(),
            Hit::Command(Command::Widgets) => self.over = Some(Over::Widgets),
            Hit::Command(Command::Theme(theme)) => {
                let theme = *theme;
                self.restyle(Style { theme, ..self.style }, tx);
            }
            Hit::Command(Command::Behind(behind)) => self.put_behind(*behind, tx),
        }
    }
}

#[cfg(test)]
mod tests;
