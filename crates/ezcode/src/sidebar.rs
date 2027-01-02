//! Session list and project filter rendered inside the contextual sidebar column.

use rune::{Current, El, HasPopup, ScrollSpec, Tx, col, el, icon, row, text};

use crate::look::{BODY, Look, MEDIUM, SMALL, SMALL_NUMBER, lies};
use crate::menu::Menu;
use crate::parts::body;
use crate::session::{Row, STANDINGS, Standing};
use crate::window::Window;
use crate::{dots, icons, rail};

/// The whole left sidebar (icon rail + contextual section column).
pub fn side(window: &Window, look: &Look) -> El {
    rail::side(window, look)
}

/// Project filter dropdown row shown above the session list.
pub fn projects_bar(window: &Window, look: &Look) -> El {
    let shown = window.only.clone().unwrap_or_else(|| "All projects".to_owned());
    let which = row()
        .key("projects")
        .role("button")
        .label(format!("Shown: {shown}"))
        .has_popup(HasPopup::Menu)
        .expanded(window.menu == Some(Menu::Only))
        .focusable(true)
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill)
        .child(body(shown, look.mut_))
        .child(icon(&icons::DOWN, 12.0).color(look.mut_))
        .on_press(|window: &mut Window| window.open_menu(Menu::Only));
    row().h(28.0).px(8.0).center_y().child(which)
}

/// Scrollable list of sessions grouped by standing.
pub fn session_list(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(8.0);
    let mut first = true;
    for standing in STANDINGS {
        let is_listed = |row: &&Row| window.only.as_ref().is_none_or(|only| row.project == *only);
        let rows = window.sessions.iter().filter(is_listed);
        let mut rows = rows.filter(|row| row.standing == standing).peekable();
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
    let said = line.waits.as_ref().unwrap_or(&line.project);
    let below = text(said.clone())
        .font(SMALL)
        .color(if waits { look.ink } else { look.mut_ })
        .truncate()
        .grow(1.0);
    let ago = text(line.ago.clone()).font(SMALL_NUMBER).color(look.mut_).min_w(16.0);
    let id = line.id.clone();
    let all = col()
        .key(format!("session-{}", line.id))
        .role("button")
        .label(format!("{}, {said}, {}", line.title, line.standing.name()))
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(window.style.spacing.session())
        .radius(look.corner(8.0))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(title)
                .child(mark(line.standing, window.tick, look)),
        )
        .child(row().gap(8.0).child(below).child(ago))
        .on_press(move |window: &mut Window, tx: &mut Tx| window.show(&id, tx));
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
