//! Crew Roles & Tags index and single-tag filtered member view.

use std::collections::BTreeMap;

use ez_protocol::CrewMemberRow;
use rune::{El, col, el, row, text};

use crate::crew_page::cards_grid;
use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::CrewSub;
use crate::look::{BODY, Look, MEDIUM, SMALL, head};
use crate::parts::{accent_button, body, button};
use crate::window::Window;

/// Renders all loaded roles (`ez-crew::load_roles`) and tag groups.
pub fn roles_and_tags(window: &Window, look: &Look) -> El {
    let header = row()
        .w_full()
        .center_y()
        .child(
            col()
                .grow(1.0)
                .child(
                    text("Roles and tags")
                        .font(head(24.0, 500.0, 32.0, -0.4))
                        .color(look.ink),
                )
                .child(body(
                    "A role sets rights. A tag groups members so you can call them with #tag.",
                    look.mut_,
                )),
        )
        .child(button("roles-back", "All crew", look).on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview));
    col()
        .w_full()
        .max_w(800.0)
        .px(28.0)
        .py(12.0)
        .gap(14.0)
        .child(header)
        .child(text("Roles").font(SMALL).color(look.mut_))
        .child(roles_list(window, look))
        .child(text("Tags").font(SMALL).color(look.mut_))
        .child(tags_list(window, look))
}

fn roles_list(window: &Window, look: &Look) -> El {
    if window.views.crew.roles.is_empty() {
        return body(
            "No role files found in .ez/roles/ or ~/.config/ezcode/roles/ yet.",
            look.mut_,
        );
    }
    let mut list = col().w_full().gap(8.0);
    for role in &window.views.crew.roles {
        list = list.child(
            row()
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .radius(look.corner(10.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(text(role.name.clone()).font(MEDIUM).color(look.ink))
                        .child(text(role.instructions.clone()).font(SMALL).color(look.mut_).wrap()),
                )
                .child(text(role.place.clone()).font(SMALL).color(look.mut_)),
        );
    }
    list
}

fn tags_list(window: &Window, look: &Look) -> El {
    let mut tags: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for m in &window.views.crew.members {
        for t in &m.tags {
            tags.entry(t.as_str()).or_default().push(m.name.as_str());
        }
    }
    let mut list = col().w_full().gap(8.0);
    for (tag, names) in tags {
        list = list.child(
            row()
                .w_full()
                .padding(12.0)
                .gap(10.0)
                .radius(look.corner(10.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(text(format!("#{tag}")).font(MEDIUM).color(look.ink).grow(1.0))
                .child(text(names.join(", ")).font(SMALL).color(look.mut_)),
        );
    }
    list
}

/// Renders crew members matching `#tag`.
pub fn tagged_view(window: &Window, tag: &str, look: &Look) -> El {
    let filtered: Vec<CrewMemberRow> = window
        .views
        .crew
        .members
        .iter()
        .filter(|m| m.tags.iter().any(|t| t == tag))
        .cloned()
        .collect();
    col()
        .w_full()
        .max_w(880.0)
        .px(28.0)
        .py(12.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(format!("#{tag}"))
                        .font(head(24.0, 500.0, 32.0, -0.4))
                        .color(look.ink)
                        .grow(1.0),
                )
                .child(
                    button("tag-back", "All crew", look)
                        .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview),
                ),
        )
        .child(cards_grid(window, &filtered, look))
}

/// Honest empty state shown when no crew members exist yet.
pub(crate) fn empty_state(window: &Window, look: &Look) -> El {
    col()
        .w_full()
        .py(56.0)
        .gap(12.0)
        .items_center()
        .child(figure(
            &window.sprites,
            SpriteKind::Nobody,
            SpriteSize::Hero,
            "Nobody yet",
        ))
        .child(
            text("Who should work with you?")
                .font(head(24.0, 500.0, 32.0, -0.4))
                .color(look.ink),
        )
        .child(
            body(
                "ezCODE brings no members. Make somebody with a job, a model, and a memory of their own.",
                look.mut_,
            )
            .wrap(),
        )
        .child(
            accent_button("crew-empty-new", "New member", look)
                .h(34.0)
                .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::NewMember),
        )
}

/// Daily schedule timeline lanes for crew members.
pub(crate) fn today_lanes(window: &Window, members: &[CrewMemberRow], look: &Look) -> El {
    let mut rows = col().w_full().gap(6.0);
    for (idx, m) in members.iter().enumerate() {
        let sprite = SpriteKind::for_member(&m.slug, m.look.as_deref());
        let next_label = m
            .schedules
            .first()
            .map(|s| s.when.clone())
            .unwrap_or_else(|| "When you ask".to_owned());
        let active_bar = m.status == "working" || m.status == "needs_you";
        let bar = row()
            .grow(1.0)
            .h(20.0)
            .px(8.0)
            .center_y()
            .radius(look.corner(4.0))
            .fill(look.fill)
            .child(
                el().h(8.0)
                    .w(if active_bar { 64.0 } else { 24.0 })
                    .ml((idx as f32 * 36.0) % 180.0)
                    .radius(4.0)
                    .fill(if active_bar { look.acc } else { look.mut_ }),
            );
        let slug = m.slug.clone();
        rows = rows.child(
            row()
                .w_full()
                .h(34.0)
                .gap(12.0)
                .center_y()
                .child(
                    row()
                        .w(116.0)
                        .gap(8.0)
                        .center_y()
                        .child(figure(&window.sprites, sprite, SpriteSize::Tiny, &m.name))
                        .child(text(m.name.clone()).font(BODY).color(look.ink).truncate())
                        .on_press(move |w: &mut Window| w.views.crew_sub = CrewSub::Member(slug.clone())),
                )
                .child(bar)
                .child(
                    row()
                        .w(124.0)
                        .justify_end()
                        .child(text(next_label).font(SMALL).color(look.mut_).truncate()),
                ),
        );
    }
    let ticks = row()
        .w_full()
        .pl(128.0)
        .pr(136.0)
        .child(text("0:00").font(SMALL).color(look.mut_).grow(1.0))
        .child(text("6:00").font(SMALL).color(look.mut_).grow(1.0))
        .child(text("12:00").font(SMALL).color(look.mut_).grow(1.0))
        .child(text("18:00").font(SMALL).color(look.mut_).grow(1.0))
        .child(text("24:00").font(SMALL).color(look.mut_));
    col().w_full().gap(6.0).child(rows).child(ticks)
}
