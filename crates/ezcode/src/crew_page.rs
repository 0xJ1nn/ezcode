//! Main Crew overview, inline Needs You card, 3-column exported 3D sprite cards, and Today lanes.

use ez_protocol::{ApprovalReply, CrewMemberRow, SessionAction, UiAction};
use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::{ChatsSub, CrewPromptAsk, CrewSub, Section};
use crate::icons;
use crate::look::{BODY, CODE, Look, MEDIUM, SMALL, TITLE, head, lies};
use crate::parts::{accent_button, body, icon_button, quiet_button};
use crate::window::Window;

/// Renders the active Crew sub-view inside the main window area.
pub fn page(window: &Window, look: &Look) -> El {
    match &window.views.crew_sub {
        CrewSub::Overview => shell(window, "Crew", content(window, look), look),
        CrewSub::Member(slug) => crate::crew_member::view(window, slug, look),
        CrewSub::NewMember => crate::crew_new::view(window, look),
        CrewSub::RolesAndTags => shell(
            window,
            "Roles and tags",
            crate::crew_roles::roles_and_tags(window, look),
            look,
        ),
        CrewSub::Tag(tag) => shell(
            window,
            &format!("#{tag}"),
            crate::crew_roles::tagged_view(window, tag, look),
            look,
        ),
    }
}

fn shell(window: &Window, title: &str, inner: El, look: &Look) -> El {
    let left = if window.side {
        row().grow(1.0)
    } else {
        row().grow(1.0).child(
            icon_button("show-side", &icons::SIDE_LEFT, "Show sidebar", look.mut_, look)
                .on_press(|w: &mut Window| w.side = true),
        )
    };
    let panel_btn = icon_button("crew-panel", &icons::SIDE_RIGHT, "Side panel", look.mut_, look)
        .on_press(|w: &mut Window| w.turn_panel());
    let top = row()
        .window_drag()
        .h(56.0)
        .px(16.0)
        .center_y()
        .child(left)
        .child(text(title.to_owned()).font(MEDIUM).color(look.ink))
        .child(row().grow(1.0).justify_end().child(panel_btn));
    let scroll = col()
        .key("crew-main-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().items_center().child(inner));
    col()
        .key("crew-sheet")
        .role("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(top)
        .child(scroll)
}

/// Overview content showing inline approvals, member cards, and daily timeline lanes.
pub fn content(window: &Window, look: &Look) -> El {
    let members = &window.views.crew.members;
    let problems = &window.views.crew.problems;
    let mut wrap = col().w_full().max_w(880.0).px(28.0).pt(8.0).pb(32.0).gap(16.0);
    if members.is_empty() && problems.is_empty() && window.views.crew_asks.is_empty() {
        return wrap.child(crate::crew_roles::empty_state(window, look));
    }
    wrap = wrap.child(header_row(look));
    for problem in problems {
        wrap = wrap.child(text(problem.clone()).font(SMALL).color(look.acc).wrap());
    }
    if !window.views.crew_asks.is_empty() {
        let mut quests = col().w_full().gap(8.0);
        for (idx, ask) in window.views.crew_asks.iter().enumerate() {
            quests = quests.child(quest_card(window, idx, ask, look));
        }
        wrap = wrap.child(quests);
    }
    wrap = wrap.child(cards_grid(window, members, look));
    if !members.is_empty() {
        wrap = wrap
            .child(row().pt(8.0).child(text("Today").font(SMALL).color(look.mut_)))
            .child(crate::crew_roles::today_lanes(window, members, look));
    }
    wrap
}

fn header_row(look: &Look) -> El {
    let heading = col()
        .grow(1.0)
        .gap(2.0)
        .child(
            text("Crew")
                .font(head(24.0, 500.0, 32.0, -0.4))
                .color(look.ink)
                .role("heading"),
        )
        .child(body("Everybody you made, and what they do right now.", look.mut_));
    let stop_all = quiet_button("crew-stop-all", "Stop all", look)
        .on_press(|w: &mut Window, tx: &mut Tx| w.say("Everybody stops after this step.".to_owned(), false, tx));
    let meet = row()
        .key("crew-meet")
        .role("button")
        .label("Meet")
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(look.fill)
        .hover_fill(look.fill2)
        .child(icon(&icons::MEET, 15.0).color(look.ink))
        .child(text("Meet").font(MEDIUM).color(look.ink))
        .on_press(|w: &mut Window| {
            w.views.chats_sub = ChatsSub::NewMeeting;
            w.go_section(Section::Chats);
        });
    let add = row()
        .key("crew-new-btn")
        .role("button")
        .label("New member")
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(look.fill)
        .hover_fill(look.fill2)
        .child(icon(&icons::PLUS, 15.0).color(look.ink))
        .child(text("New member").font(MEDIUM).color(look.ink))
        .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::NewMember);
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(heading)
        .child(stop_all)
        .child(meet)
        .child(add)
}

/// Inline Needs You approval card with command chip and decision actions.
pub(crate) fn quest_card(window: &Window, idx: usize, ask: &CrewPromptAsk, look: &Look) -> El {
    let sprite = SpriteKind::for_member(&ask.member, None);
    let cmd_chip = row().px(6.0).py(2.0).radius(look.corner(4.0)).fill(look.fill).child(
        text(ask.command.clone())
            .font(rune::TextStyle { family: CODE, ..SMALL })
            .color(look.ink),
    );
    let info = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(text(ask.from.clone()).font(SMALL).color(look.mut_))
        .child(text(ask.title.clone()).font(TITLE).color(look.ink))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(cmd_chip)
                .child(text(ask.context.clone()).font(SMALL).color(look.mut_)),
        );
    let (deny, allow) = quest_buttons(idx, &ask.live_session, look);
    row()
        .key(format!("quest-{idx}"))
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(16.0)
        .center_y()
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(figure(&window.sprites, sprite, SpriteSize::Quest, &ask.member))
        .child(info)
        .child(deny)
        .child(allow)
}

fn quest_buttons(idx: usize, live_session: &Option<(String, u64)>, look: &Look) -> (El, El) {
    let (live_deny, live_allow) = (live_session.clone(), live_session.clone());
    let deny = quiet_button("quest-deny", "Don't allow", look)
        .h(32.0)
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            if let Some((sid, num)) = &live_deny {
                w.act(UiAction::Session(
                    sid.clone(),
                    SessionAction::Approve(*num, ApprovalReply::Deny),
                ));
            }
            if idx < w.views.crew_asks.len() {
                w.views.crew_asks.remove(idx);
            }
            w.say("They were told no.".to_owned(), false, tx);
        });
    let allow =
        accent_button("quest-allow", "Allow once", look)
            .h(32.0)
            .on_press(move |w: &mut Window, tx: &mut Tx| {
                if let Some((sid, num)) = &live_allow {
                    w.act(UiAction::Session(
                        sid.clone(),
                        SessionAction::Approve(*num, ApprovalReply::AllowOnce),
                    ));
                }
                if idx < w.views.crew_asks.len() {
                    w.views.crew_asks.remove(idx);
                }
                w.say("Allowed once.".to_owned(), false, tx);
            });
    (deny, allow)
}

/// 3-column grid of crew member cards plus the `+ New member` card.
pub(crate) fn cards_grid(window: &Window, members: &[CrewMemberRow], look: &Look) -> El {
    let mut cards: Vec<El> = members.iter().map(|m| member_card(window, m, look)).collect();
    cards.push(new_member_card(window, look));
    let mut grid = col().w_full().gap(10.0);
    let mut iter = cards.into_iter().peekable();
    while iter.peek().is_some() {
        let mut line = row().w_full().gap(10.0);
        let mut count = 0usize;
        for card in iter.by_ref().take(3) {
            line = line.child(card);
            count += 1;
        }
        while count < 3 {
            line = line.child(el().grow(1.0).min_w(0.0));
            count += 1;
        }
        grid = grid.child(line);
    }
    grid
}

fn member_card(window: &Window, member: &CrewMemberRow, look: &Look) -> El {
    let sprite = SpriteKind::for_member(&member.slug, member.look.as_deref());
    let role = member
        .role_title
        .as_deref()
        .or(member.role.as_deref())
        .unwrap_or("Crew");
    let right_foot = member_footer_right(member);
    let slug = member.slug.clone();
    col()
        .key(format!("crew-{}", member.slug))
        .role("button")
        .label(format!("{}, {role}, {}, {right_foot}", member.name, member.status))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .px(16.0)
        .pt(8.0)
        .pb(16.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .hover_fill(look.fill)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(
            row()
                .w_full()
                .justify_center()
                .child(figure(&window.sprites, sprite, SpriteSize::Card, &member.name)),
        )
        .child(member_card_text(member, role, &right_foot, look))
        .on_press(move |w: &mut Window| w.views.crew_sub = CrewSub::Member(slug.clone()))
}

fn member_card_text(member: &CrewMemberRow, role: &str, right_foot: &str, look: &Look) -> El {
    let doing = member_doing(member);
    let tags_line = member
        .tags
        .iter()
        .map(|t| format!("#{t}"))
        .collect::<Vec<_>>()
        .join(" ");
    let doing_color = if member.status == "needs_you" || member.status == "working" {
        look.ink
    } else {
        look.mut_
    };
    let desc = if member.does.is_empty() {
        "Custom crew member"
    } else {
        &member.does
    };
    col()
        .w_full()
        .child(
            row()
                .mt(4.0)
                .gap(8.0)
                .center_y()
                .child(
                    text(member.name.clone())
                        .font(head(20.0, 500.0, 26.0, -0.2))
                        .color(look.ink),
                )
                .child(text(role.to_owned()).font(SMALL).color(look.mut_).truncate()),
        )
        .child(text(desc.to_owned()).font(BODY).color(look.mut_).truncate())
        .child(
            row()
                .mt(10.0)
                .child(text(doing).font(BODY).color(doing_color).truncate()),
        )
        .child(
            row()
                .w_full()
                .mt(10.0)
                .gap(8.0)
                .child(text(tags_line).font(SMALL).color(look.mut_).grow(1.0).truncate())
                .child(text(right_foot.to_owned()).font(SMALL).color(look.mut_)),
        )
}

fn member_doing(member: &CrewMemberRow) -> String {
    if !member.notes.is_empty() {
        member.notes.clone()
    } else if let Some(first) = member.schedules.first() {
        first.task.clone()
    } else {
        member.status.clone()
    }
}

fn member_footer_right(member: &CrewMemberRow) -> String {
    if !member.schedules.is_empty() {
        let first = &member.schedules[0];
        let is_elapsed = first.when.ends_with("min")
            || (first.when.len() <= 5 && first.when.contains(':'))
            || first.when.contains(',');
        if is_elapsed {
            return first.when.clone();
        }
        let active = member.schedules.iter().filter(|s| s.enabled).count();
        return format!("{active}/{} schedule(s)", member.schedules.len());
    }
    member.status.clone()
}

fn new_member_card(window: &Window, look: &Look) -> El {
    col()
        .key("crew-add-card")
        .role("button")
        .label("New member")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .px(16.0)
        .pt(8.0)
        .pb(16.0)
        .radius(look.corner(12.0))
        .fill(look.bg)
        .hover_fill(look.fill)
        .box_shadow(look.ring())
        .child(row().w_full().justify_center().child(figure(
            &window.sprites,
            SpriteKind::Nobody,
            SpriteSize::Card,
            "New member",
        )))
        .child(
            row()
                .mt(4.0)
                .child(text("New member").font(head(20.0, 500.0, 26.0, -0.2)).color(look.ink)),
        )
        .child(body("In your own words, or bring one over", look.mut_).wrap())
        .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::NewMember)
}
