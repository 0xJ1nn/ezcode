//! The providers there are: those that are connected, those most people have a key for, and all others.

use std::rc::Rc;

use rune::{El, ScrollSpec, Transition, Tx, col, el, icon, row, text, text_input};

use crate::connect::host;
use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_NUMBER, blend, head};
use crate::menu::Menu;
use crate::offers::{initials, provider_name};
use crate::parts::{ICON, icon_button};
use crate::signal::tile;
use crate::window::Window;
use crate::{icons, key_form};

/// How wide the sheet is.
pub const WIDE: f32 = 480.0;
/// The height of a provider in the list.
const TALL: f32 = 56.0;
/// The providers most people have a key for, and what each is known for.
const POPULAR: [(&str, &str); 4] = [
    ("anthropic", "Claude"),
    ("openai", "GPT"),
    ("google", "Gemini"),
    ("openrouter", "Every maker, one key"),
];
/// The programs that run models on this computer and ask for no key.
pub const HERE: [&str; 2] = ["ollama", "lmstudio"];

/// One line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    /// The name of a part.
    Head(&'static str),
    /// A provider.
    Provider(Known),
    /// A server of your own.
    Another,
}

/// What is known about a provider.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Its id.
    pub id: String,
    /// Its name, as people know it.
    pub name: String,
    /// A few words about it.
    pub about: String,
    /// How many models it has.
    pub models: usize,
    /// Whether it can be used.
    pub connected: bool,
    /// Where it answers, when that is known.
    pub address: Option<String>,
    /// Its page about models and keys.
    pub page: Option<String>,
}

/// The sheet: the form of the provider you picked, or the list.
pub fn sheet(window: &Window, look: &Look) -> El {
    match &window.connect.form {
        Some(form) => key_form::sheet(form, window, look),
        None => list(window, look),
    }
}

/// The bar at the top of a sheet. `before` stands to the left of its name.
pub fn top(before: Option<El>, name: &str, look: &Look) -> El {
    let title = text(name.to_owned())
        .font(head(20.0, 500.0, 28.0, -0.2))
        .color(look.ink)
        .role("heading");
    let close = icon_button("close-sheet", &icons::CLOSE, "Close", look.mut_, look);
    row()
        .w_full()
        .h(56.0)
        .pl(24.0)
        .pr(16.0)
        .gap(16.0)
        .center_y()
        .children(before)
        .child(title.grow(1.0))
        .child(close.on_press(|window: &mut Window| window.over = None))
}

fn list(window: &Window, look: &Look) -> El {
    let look = *look;
    let search = text_input(&window.connect.search, BODY)
        .key("find-provider")
        .label("Search providers")
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .placeholder("Search providers\u{2026}", look.mut_)
        .grow(1.0)
        .min_w(0.0)
        .autofocus()
        .on_edit(|window: &mut Window| &mut window.connect.search);
    let search = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::FIND, ICON).color(look.mut_))
        .child(search)
        .child(el().absolute(0.0, 48.0).w(WIDE).h(1.0).fill(look.hair));
    let lines = Rc::new(lines(window));
    let names = Rc::clone(&lines);
    let rows = col().key("provider-rows").w_full().virtual_rows(
        lines.len(),
        TALL,
        move |_: &Window, at| names.get(at).map_or_else(String::new, name_of_line).into(),
        move |_: &Window, at| {
            lines
                .get(at)
                .map_or_else(el, |one| line(one, &look))
                .transition(Transition::none())
        },
    );
    let rows = col()
        .key("providers")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().padding(4.0).child(rows));
    col()
        .w_full()
        .child(top(None, "Providers", &look))
        .child(search)
        .child(rows)
}

fn name_of_line(line: &Line) -> String {
    match line {
        Line::Head(name) => format!("head-{name}"),
        Line::Provider(known) => format!("provider-{}", known.id),
        Line::Another => "another-server".to_owned(),
    }
}

fn line(line: &Line, look: &Look) -> El {
    match line {
        Line::Head(name) => {
            let name = text(*name).font(SMALL).color(look.mut_).role("heading");
            row().w_full().pt(8.0).px(12.0).pb(4.0).child(name)
        }
        Line::Provider(known) => {
            let id = known.id.clone();
            let menu = known.connected && HERE.contains(&known.id.as_str());
            provider(known, look).on_press(move |window: &mut Window, _: &mut Tx| {
                if menu {
                    window.over = None;
                    window.open_menu(Menu::Model);
                } else {
                    window.connect_to(Some(&id));
                }
            })
        }
        Line::Another => {
            let about = "Any address that speaks the OpenAI format";
            entry(tile(None, look.mut_, look.fill2, look), "Another server", about, look)
                .child(arrow(look))
                .key("another-server")
                .on_press(|window: &mut Window| window.connect_to(None))
        }
    }
}

fn provider(known: &Known, look: &Look) -> El {
    let (ink, fill) = if known.connected {
        (look.acc, blend(look.up, look.acc, 0.16))
    } else {
        (look.mut_, look.fill2)
    };
    let sign = tile(Some(&initials(&known.name)), ink, fill, look);
    let one = entry(sign, &known.name, &known.about, look).key(format!("provider-{}", known.id));
    let count = match known.models {
        0 => None,
        1 => Some("1 model".to_owned()),
        many => Some(format!("{many} models")),
    };
    let one = one
        .children(count.map(|count| text(count).font(SMALL_NUMBER).color(look.mut_)))
        .child(arrow(look));
    if !known.connected {
        return one;
    }
    let light = [(0.0, look.acc.alpha(0.13)), (1.0, look.acc.alpha(0.0))];
    one.radial_gradient([0.96, 1.2], [(WIDE - 8.0) * 0.6, TALL * 1.2], light)
}

fn arrow(look: &Look) -> El {
    row().pl(4.0).child(icon(&icons::RIGHT, 14.0).color(look.mut_))
}

fn entry(sign: El, name: &str, about: &str, look: &Look) -> El {
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(name.to_owned()).font(MEDIUM).color(look.ink).truncate());
    let words = if about.is_empty() {
        words
    } else {
        words.child(text(about.to_owned()).font(SMALL).color(look.mut_).truncate())
    };
    row()
        .role("button")
        .label(format!("{name}, {about}"))
        .focusable(true)
        .w_full()
        .h(TALL)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(look.corner(12.0))
        .hover_fill(look.fill)
        .child(sign)
        .child(words)
}

/// What the list shows for what is searched.
fn lines(window: &Window) -> Vec<Line> {
    let words = window.connect.search.text.trim().to_lowercase();
    let has = |known: &&Known| known.name.to_lowercase().contains(&words) || known.id.contains(&words);
    let all = &window.connect.providers;
    let place = |known: &Known| POPULAR.iter().position(|(id, _)| *id == known.id);
    let part = |head: &'static str, some: Vec<&Known>| {
        let some: Vec<Line> = some.into_iter().filter(has).cloned().map(Line::Provider).collect();
        let head = (!some.is_empty()).then_some(Line::Head(head));
        head.into_iter().chain(some).collect::<Vec<_>>()
    };
    let connected = all.iter().filter(|known| known.connected).collect();
    let mut popular: Vec<&Known> = all
        .iter()
        .filter(|known| !known.connected && place(known).is_some())
        .collect();
    popular.sort_by_key(|known| place(known));
    let others = all
        .iter()
        .filter(|known| !known.connected && place(known).is_none())
        .collect();
    let mut lines = part("Connected", connected);
    let mut free = part("Not connected", popular);
    if "another server".contains(&words) {
        if free.is_empty() {
            free.push(Line::Head("Not connected"));
        }
        free.push(Line::Another);
    }
    lines.extend(free);
    lines.extend(part("Every other provider", others));
    lines
}

impl Window {
    /// Every provider there is, by name.
    pub(crate) fn known_providers(&self) -> Vec<Known> {
        let Some(live) = &self.live else { return Vec::new() };
        let own = live.config.providers.keys();
        let mut ids: Vec<&String> = live.models.providers.keys().chain(&live.usable).chain(own).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut all: Vec<Known> = ids.into_iter().map(|id| self.known(id)).collect();
        all.sort_by_cached_key(|known| known.name.to_lowercase());
        all
    }

    /// What is known about one provider.
    pub(crate) fn known(&self, id: &str) -> Known {
        let Some(live) = &self.live else {
            return Known::default();
        };
        let entry = live.models.provider(id);
        let own = live.config.providers.get(id);
        let own = own.and_then(|settings| settings.base_url.as_ref());
        let listed = entry.and_then(|entry| entry.address.as_ref());
        let address = own.filter(|address| !address.trim().is_empty()).or(listed).cloned();
        let connected = live.usable.iter().any(|usable| usable == id);
        Known {
            name: provider_name(&live.models, id),
            about: about(id, connected, address.as_deref()),
            models: live.models.models_of(id).count(),
            page: entry.and_then(|entry| entry.docs.clone()),
            id: id.to_owned(),
            connected,
            address,
        }
    }
}

fn about(id: &str, connected: bool, address: Option<&str>) -> String {
    if connected && HERE.contains(&id) {
        let here = if cfg!(target_os = "macos") {
            "this Mac"
        } else {
            "this computer"
        };
        return format!("Runs on {here}, no key needed");
    }
    match POPULAR.iter().find(|(known, _)| *known == id) {
        Some((_, about)) => (*about).to_owned(),
        None => address.map(host).unwrap_or_default().to_owned(),
    }
}
