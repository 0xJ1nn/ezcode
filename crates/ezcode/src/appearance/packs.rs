//! Live look packs discovered by `ez-server` (`ez-looks`), shown in the Appearance sheet.

use ez_protocol::{LookPackPlace, LookPackRow, LooksNews};
use rune::{El, col, row, text};

use crate::look::{Look, MEDIUM, SMALL};
use crate::parts::body;
use crate::window::Window;

/// Live look-pack state received from `ez-server` (`UiUpdate::Looks`).
#[derive(Debug, Default)]
pub struct LooksState {
    /// Validated look packs discovered in user and project pack folders.
    pub packs: Vec<LookPackRow>,
    /// Non-fatal problems reported while validating packs.
    pub problems: Vec<String>,
    /// Currently selected pack slug (when chosen by the user).
    pub selected: Option<String>,
}

impl Window {
    /// Applies incoming `UiUpdate::Looks` news from `ez-server`.
    pub(crate) fn hear_looks(&mut self, news: LooksNews) {
        match news {
            LooksNews::List { packs, problems } => {
                self.views.looks.packs = packs;
                self.views.looks.problems = problems;
            }
            LooksNews::CustomResolved {
                slug,
                resolved_state,
                path,
                problem,
            } => {
                self.views.own_look.status = Some(match problem {
                    Some(err) => (err, true),
                    None => (format!("Saved `{slug}` (resolved `{resolved_state}` -> {path})"), false),
                });
            }
        }
    }
}

/// Renders discovered `ez-looks` packs below the built-in theme and appearance controls.
pub(crate) fn section(window: &Window, look: &Look) -> El {
    let heading = text("Look packs").font(MEDIUM).color(look.ink).role("heading");
    let mut list = col().w_full().pt(20.0).gap(8.0).child(heading);
    for problem in &window.views.looks.problems {
        list = list.child(text(problem.clone()).font(SMALL).color(look.acc).wrap());
    }
    if window.views.looks.packs.is_empty() {
        return list.child(
            body(
                "No custom packs found in ~/.config/ezcode/packs or .ez/packs.",
                look.mut_,
            )
            .wrap(),
        );
    }
    for pack in &window.views.looks.packs {
        list = list.child(pack_row(pack, window, look));
    }
    list
}

fn pack_row(pack: &LookPackRow, window: &Window, look: &Look) -> El {
    let chosen = window.views.looks.selected.as_deref() == Some(pack.name.as_str());
    let scope = match pack.place {
        LookPackPlace::Builtin => "Built-in",
        LookPackPlace::User => "Personal",
        LookPackPlace::Project => "This project",
    };
    let looks_summary = if pack.looks.is_empty() {
        "Theme colours only".to_owned()
    } else {
        pack.looks
            .iter()
            .map(|entry| format!("{} ({}: {})", entry.name, entry.kind, entry.resolved_state))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let subtitle = format!("{scope} · {} · {looks_summary}", pack.license);
    let slug = pack.name.clone();
    let card = row()
        .key(format!("look-pack-{}", pack.name))
        .role("radio")
        .label(pack.title.clone())
        .checked(chosen)
        .focusable(true)
        .w_full()
        .padding(10.0)
        .gap(10.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(if chosen { look.fill2 } else { look.fill })
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text(pack.title.clone()).font(MEDIUM).color(look.ink))
                .child(text(subtitle).font(SMALL).color(look.mut_).wrap()),
        )
        .on_press(move |w: &mut Window| w.views.looks.selected = Some(slug.clone()));
    if chosen {
        card.box_shadow(crate::look::ring(look.mark()))
    } else {
        card
    }
}
