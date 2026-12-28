//! The left side: where you can go, and every session by where it stands.

use rune::{Current, El, Icon, ScrollSpec, col, el, icon, row, text};

use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_MEDIUM, SMALL_NUMBER, head, lies};
use crate::parts::{ICON, body, icon_button};
use crate::session::{Row, STANDINGS, Standing};
use crate::window::Window;
use crate::{dots, icons};

const PLACES: [(&Icon, &str, &str); 6] = [
    (&icons::PLUS, "New session", "\u{2318}N"),
    (&icons::FIND, "Search", "\u{2318}K"),
    (&icons::CREW, "Crew", ""),
    (&icons::BOLT, "Skills", ""),
    (&icons::CLOCK, "Schedules", ""),
    (&icons::BOOK, "Vault", ""),
];

/// The whole side.
pub fn side(window: &Window, look: &Look) -> El {
    let hide = icon_button("hide-side", &icons::SIDE_LEFT, "Hide sidebar", look.mut_, look)
        .on_press(|window: &mut Window| window.side = false);
    let bar = row()
        .window_drag()
        .h(48.0)
        .pl(16.0)
        .pr(12.0)
        .center_y()
        .justify_end()
        .child(hide);
    let places = PLACES
        .iter()
        .fold(col().px(8.0).role("navigation").label("Main"), |all, place| {
            all.child(go(place, look))
        });
    col()
        .key("side")
        .role("complementary")
        .label("Sessions")
        .w(256.0)
        .h_full()
        .child(bar)
        .child(wordmark(look))
        .child(places)
        .child(heading(look))
        .child(list(window, look))
        .child(you(window, look))
}

/// The logo in words.
fn wordmark(look: &Look) -> El {
    let code = text("code").font(head(26.0, 500.0, 26.0, -0.78)).color(look.ink);
    let ez = text("ez")
        .font(head(10.92, 600.0, 10.92, 0.0))
        .color(look.acc)
        .absolute(58.1, -0.2);
    row()
        .h(43.5)
        .pt(4.0)
        .px(16.0)
        .role("img")
        .label("ezCODE")
        .child(el().child(code).child(ez))
}

fn go((what, name, keys): &(&'static Icon, &'static str, &'static str), look: &Look) -> El {
    let words = body(*name, look.ink).grow(1.0);
    let line = row()
        .key(format!("go-{name}"))
        .role("button")
        .label(*name)
        .focusable(true)
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover_fill(look.fill)
        .child(icon(*what, ICON).color(look.mut_))
        .child(words)
        .on_press(crate::parts::later);
    if keys.is_empty() {
        line
    } else {
        line.child(text(*keys).font(SMALL).color(look.mut_))
    }
}

fn heading(look: &Look) -> El {
    let which = row()
        .key("projects")
        .role("button")
        .label("All projects")
        .focusable(true)
        .h(24.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover_fill(look.fill)
        .child(body("All projects", look.mut_))
        .child(icon(&icons::DOWN, 12.0).color(look.mut_))
        .on_press(crate::parts::later);
    let name = text("Sessions").font(MEDIUM).color(look.ink).role("heading").grow(1.0);
    row()
        .h(32.0)
        .mt(12.0)
        .pl(16.0)
        .pr(8.0)
        .center_y()
        .child(name)
        .child(which)
}

fn list(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(8.0).pb(8.0);
    let mut first = true;
    for standing in STANDINGS {
        let mut rows = window.sessions.iter().filter(|row| row.standing == standing).peekable();
        if rows.peek().is_none() {
            continue;
        }
        let above = if first { 4.0 } else { 12.0 };
        first = false;
        let name = text(standing.name()).font(SMALL).color(look.mut_).role("heading");
        all = all.child(row().pt(above).pb(4.0).px(8.0).child(name));
        all = rows.fold(all, |all, row| all.child(session(row, window, look)));
    }
    col()
        .key("list")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all)
}

fn session(line: &Row, window: &Window, look: &Look) -> El {
    let shown = window.shown.as_deref() == Some(line.id.as_str());
    let title = text(line.title.clone())
        .font(if shown { MEDIUM } else { BODY })
        .color(look.ink)
        .truncate()
        .grow(1.0);
    let waits = line.standing == Standing::NeedsYou;
    let below = text(line.below.clone())
        .font(SMALL)
        .color(if waits { look.ink } else { look.mut_ })
        .truncate()
        .grow(1.0);
    let ago = text(line.ago.clone()).font(SMALL_NUMBER).color(look.mut_).min_w(16.0);
    let id = line.id.clone();
    let all = col()
        .key(format!("session-{}", line.id))
        .role("button")
        .label(format!("{}, {}, {}", line.title, line.below, line.standing.name()))
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(6.0)
        .radius(8.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(title)
                .child(mark(line.standing, window.tick, look)),
        )
        .child(row().gap(8.0).child(below).child(ago))
        .on_press(move |window: &mut Window| window.show(&id));
    if shown {
        return all
            .current(Current::Page)
            .fill(look.bg)
            .box_shadow(lies())
            .box_shadow(look.ring());
    }
    all.hover_fill(look.fill)
}

/// Where a session stands: a moving light while it works, a dot when it needs you, a ring when it is ready.
pub fn mark(standing: Standing, tick: usize, look: &Look) -> El {
    let slot = row().size(16.0, 16.0).center();
    match standing {
        Standing::Working => slot.child(dots::working(tick, look.dots())),
        Standing::NeedsYou => slot.child(el().size(8.0, 8.0).radius(4.0).fill(look.acc)),
        Standing::Ready => slot.child(el().size(8.0, 8.0).radius(4.0).border(1.5, look.mut_)),
        Standing::Done => slot,
    }
}

fn you(window: &Window, look: &Look) -> El {
    let first = window
        .name
        .split(' ')
        .filter_map(|word| word.chars().next())
        .collect::<String>();
    let round = row().size(24.0, 24.0).center().radius(12.0).fill(look.fill2);
    let round = round.child(text(first).font(SMALL_MEDIUM).color(look.ink));
    let gear = icon_button("appearance", &icons::GEAR, "Appearance", look.mut_, look).on_press(crate::parts::later);
    let name = body(window.name.clone(), look.ink).truncate().grow(1.0);
    row()
        .h(48.0)
        .pl(16.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .child(round)
        .child(name)
        .child(gear)
}
