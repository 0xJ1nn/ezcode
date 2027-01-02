//! Schedules, Vault, and unified Needs You full-page views.

use ez_protocol::ApprovalReply;
use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use crate::crew_page::quest_card;
use crate::crew_roles::today_lanes;
use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::{ChatsSub, CrewSub, Section};
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head, lies};
use crate::parts::{accent_button, body, button, icon_button, quiet_button};
use crate::session::Standing;
use crate::window::Window;

/// Renders the Schedules page backed by live `ez-crew` member schedules.
pub fn schedules_page(window: &Window, look: &Look) -> El {
    let list = schedules_list(window, look);
    let mut inner = col()
        .w_full()
        .max_w(860.0)
        .px(28.0)
        .py(16.0)
        .gap(16.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .child(text("Schedules").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
                        .child(body("Work and meetings that start on their own.", look.mut_)),
                )
                .child(button("sched-new-meet", "Meeting", look).on_press(|w: &mut Window| {
                    w.views.chats_sub = ChatsSub::NewMeeting;
                    w.go_section(Section::Chats);
                })),
        )
        .child(list);
    if !window.views.crew.members.is_empty() {
        inner = inner
            .child(text("Today").font(SMALL).color(look.mut_))
            .child(today_lanes(window, &window.views.crew.members, look));
    }
    frame(window, "Schedules", inner, look)
}

fn schedules_list(window: &Window, look: &Look) -> El {
    let mut list = col().w_full().gap(8.0);
    let mut count = 0usize;
    for member in &window.views.crew.members {
        let sprite = SpriteKind::for_member(&member.slug, member.look.as_deref());
        for sched in &member.schedules {
            count += 1;
            let slug = member.slug.clone();
            let valid_tag = if sched.valid { "Valid" } else { "Invalid trigger" };
            list = list.child(
                row()
                    .w_full()
                    .padding(12.0)
                    .gap(12.0)
                    .center_y()
                    .radius(look.corner(10.0))
                    .fill(look.up)
                    .box_shadow(look.ring())
                    .child(figure(&window.sprites, sprite, SpriteSize::Row, &member.name))
                    .child(
                        col()
                            .grow(1.0)
                            .gap(2.0)
                            .child(text(sched.task.clone()).font(MEDIUM).color(look.ink))
                            .child(
                                text(format!("{} \u{00b7} {} \u{00b7} {valid_tag}", member.name, sched.when))
                                    .font(SMALL)
                                    .color(look.mut_),
                            ),
                    )
                    .child(
                        quiet_button("sched-open-member", "Open", look).on_press(move |w: &mut Window| {
                            w.views.crew_sub = CrewSub::Member(slug.clone());
                            w.section = Section::Crew;
                        }),
                    ),
            );
        }
    }
    if count == 0 {
        return list.child(body(
            "No schedules configured yet. Add a schedule when creating or editing a crew member.",
            look.mut_,
        ));
    }
    list
}

/// Renders the Vault page (saved meeting decisions + planned status for `ez-memory`).
pub fn vault_page(window: &Window, look: &Look) -> El {
    let mut inner = col()
        .w_full()
        .max_w(820.0)
        .px(28.0)
        .py(16.0)
        .gap(14.0)
        .child(text("Vault").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
        .child(
            body(
                "Markdown memory vault (ez-memory) is planned. Recorded meeting decisions appear below.",
                look.mut_,
            )
            .wrap(),
        );
    let decided: Vec<_> = window
        .views
        .crew
        .meetings
        .iter()
        .filter(|m| m.decision.is_some())
        .collect();
    if decided.is_empty() {
        inner = inner.child(
            col()
                .w_full()
                .padding(28.0)
                .items_center()
                .gap(8.0)
                .radius(look.corner(12.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(icon(&icons::BOOK, 28.0).color(look.mut_))
                .child(text("Planned — Markdown memory vault").font(MEDIUM).color(look.ink))
                .child(body(
                    "Finish a meeting to preview its Markdown decision note here.",
                    look.mut_,
                )),
        );
    } else {
        for m in decided {
            inner = inner.child(
                col()
                    .w_full()
                    .padding(14.0)
                    .gap(6.0)
                    .radius(look.corner(12.0))
                    .fill(look.up)
                    .box_shadow(look.ring())
                    .child(text(m.question.clone()).font(MEDIUM).color(look.ink))
                    .child(body(m.vault_markdown.clone(), look.mut_).wrap()),
            );
        }
    }
    frame(window, "Vault", inner, look)
}

/// Renders the unified Needs You page aggregating every waiting approval across sessions and crew.
pub fn needs_page(window: &Window, look: &Look) -> El {
    let cards = needs_cards(window, look);
    let inner = col()
        .w_full()
        .max_w(860.0)
        .px(28.0)
        .py(16.0)
        .gap(16.0)
        .child(
            col()
                .gap(4.0)
                .child(text("Needs you").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
                .child(body("Every question waiting across sessions and crew.", look.mut_)),
        )
        .child(cards);
    frame(window, "Needs you", inner, look)
}

fn needs_cards(window: &Window, look: &Look) -> El {
    let mut cards = col().w_full().gap(10.0);
    let mut total = 0usize;
    for (idx, ask) in window.views.crew_asks.iter().enumerate() {
        total += 1;
        cards = cards.child(quest_card(window, idx, ask, look));
    }
    if let Some(ask) = &window.tale.ask {
        total += 1;
        cards = cards.child(active_ask_card(ask.number, &ask.title, &ask.detail, look));
    }
    for ses in window.sessions.iter().filter(|r| r.standing == Standing::NeedsYou) {
        if window.shown.as_deref() == Some(ses.id.as_str()) && window.tale.ask.is_some() {
            continue;
        }
        total += 1;
        cards = cards.child(waiting_session_card(ses, look));
    }
    if total == 0 {
        return cards.child(body("Nothing waits for you right now.", look.mut_));
    }
    cards
}

fn active_ask_card(num: u64, title: &str, detail: &str, look: &Look) -> El {
    row()
        .key("need-active-ask")
        .w_full()
        .padding(14.0)
        .gap(14.0)
        .center_y()
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(icon(&icons::CHAT, 20.0).color(look.acc))
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text(title.to_owned()).font(MEDIUM).color(look.ink))
                .child(body(detail, look.mut_).wrap()),
        )
        .child(
            quiet_button("need-deny-active", "Don't allow", look)
                .on_press(move |w: &mut Window| w.answer(num, ApprovalReply::Deny)),
        )
        .child(
            accent_button("need-allow-active", "Allow once", look)
                .on_press(move |w: &mut Window| w.answer(num, ApprovalReply::AllowOnce)),
        )
}

fn waiting_session_card(ses: &crate::session::Row, look: &Look) -> El {
    let id = ses.id.clone();
    row()
        .key(format!("need-row-{}", ses.id))
        .w_full()
        .padding(14.0)
        .gap(14.0)
        .center_y()
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(icon(&icons::CHAT, 20.0).color(look.acc))
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text(ses.title.clone()).font(MEDIUM).color(look.ink))
                .child(
                    text(ses.waits.clone().unwrap_or_else(|| ses.project.clone()))
                        .font(BODY)
                        .color(look.mut_),
                ),
        )
        .child(
            accent_button("need-open-ses", "Open session", look).on_press(move |w: &mut Window, tx: &mut Tx| {
                w.section = Section::Sessions;
                w.show(&id, tx);
            }),
        )
}

fn frame(window: &Window, title: &str, inner: El, look: &Look) -> El {
    let left = if window.side {
        row().grow(1.0)
    } else {
        row().grow(1.0).child(
            icon_button("show-side", &icons::SIDE_LEFT, "Show sidebar", look.mut_, look)
                .on_press(|w: &mut Window| w.side = true),
        )
    };
    let top = row()
        .window_drag()
        .h(56.0)
        .px(16.0)
        .center_y()
        .child(left)
        .child(text(title.to_owned()).font(MEDIUM).color(look.ink))
        .child(row().grow(1.0));
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(top)
        .child(
            col()
                .key(format!("page-scroll-{title}"))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(col().w_full().items_center().child(inner)),
        )
}
