//! Contextual sidebar lists for Crew, Chats, Extensions, Schedules, Vault, and Needs You.

use std::collections::BTreeMap;

use ez_protocol::CrewMemberRow;
use rune::{El, Icon, ScrollSpec, Tx, col, icon, row, text};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::{ChatsSub, CrewSub, ExtSub, Section};
use crate::icons;
use crate::look::{BODY, Look, SMALL};
use crate::parts::body;
use crate::session::Standing;
use crate::window::Window;

/// Contextual sidebar list for the Crew section.
pub fn crew_col(window: &Window, look: &Look) -> El {
    let members = &window.views.crew.members;
    if members.is_empty() {
        return col()
            .px(12.0)
            .py(8.0)
            .child(body("Everybody you make shows up here.", look.mut_).wrap());
    }
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    type GroupRule = (&'static str, fn(&CrewMemberRow) -> bool, bool);
    let groups: [GroupRule; 3] = [
        ("Needs you", |m| m.status == "needs_you", true),
        ("Working", |m| m.status == "working", false),
        ("Resting", |m| m.status != "needs_you" && m.status != "working", false),
    ];
    for (title, pred, hot) in groups {
        let group: Vec<&CrewMemberRow> = members.iter().filter(|m| pred(m)).collect();
        if group.is_empty() {
            continue;
        }
        all = all.child(group_heading(title, hot.then_some(group.len()), hot, look));
        for member in group {
            all = all.child(crew_row(window, member, look));
        }
    }
    let mut tag_map: BTreeMap<&str, Vec<&CrewMemberRow>> = BTreeMap::new();
    for member in members {
        for tag in &member.tags {
            tag_map.entry(tag.as_str()).or_default().push(member);
        }
    }
    if !tag_map.is_empty() {
        all = all.child(group_heading("Tags", None, false, look));
        for (tag, list) in tag_map {
            all = all.child(tag_row(window, tag, &list, look));
        }
    }
    let roles_active = matches!(window.views.crew_sub, CrewSub::RolesAndTags);
    all = all.child(
        nav_row("col-roles", &icons::TAG, "Roles and tags", None, roles_active, look)
            .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::RolesAndTags),
    );
    col()
        .key("crew-col-list")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all)
}

fn crew_row(window: &Window, member: &CrewMemberRow, look: &Look) -> El {
    let active = matches!(&window.views.crew_sub, CrewSub::Member(s) if s == &member.slug);
    let role = member
        .role_title
        .as_deref()
        .or(member.role.as_deref())
        .unwrap_or("Crew");
    let sprite = SpriteKind::for_member(&member.slug, member.look.as_deref());
    let slug = member.slug.clone();
    let row_el = row()
        .key(format!("col-crew-{}", member.slug))
        .role("button")
        .label(format!("{}, {role}", member.name))
        .focusable(true)
        .w_full()
        .h(48.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill)
        .child(figure(&window.sprites, sprite, SpriteSize::Row, &member.name))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(member.name.clone()).font(BODY).color(look.ink).truncate())
                .child(text(role.to_owned()).font(SMALL).color(look.mut_).truncate()),
        )
        .on_press(move |w: &mut Window| w.views.crew_sub = CrewSub::Member(slug.clone()));
    if active { row_el.fill(look.fill2) } else { row_el }
}

fn tag_row(window: &Window, tag: &str, members: &[&CrewMemberRow], look: &Look) -> El {
    let active = matches!(&window.views.crew_sub, CrewSub::Tag(t) if t == tag);
    let t = tag.to_owned();
    let mut faces = row().center_y();
    for m in members.iter().take(3) {
        let sprite = SpriteKind::for_member(&m.slug, m.look.as_deref());
        faces = faces.child(figure(&window.sprites, sprite, SpriteSize::Tiny, &m.name));
    }
    let row_el = row()
        .key(format!("col-tag-{tag}"))
        .role("button")
        .label(format!("Tag #{tag}"))
        .focusable(true)
        .w_full()
        .h(38.0)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill)
        .child(row().w(24.0).center().child(text("#").font(BODY).color(look.mut_)))
        .child(text(tag.to_owned()).font(BODY).color(look.ink).grow(1.0).truncate())
        .child(faces)
        .on_press(move |w: &mut Window| w.views.crew_sub = CrewSub::Tag(t.clone()));
    if active { row_el.fill(look.fill2) } else { row_el }
}

/// Contextual sidebar list for the Chats section.
pub fn chats_col(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    if !window.views.crew.meetings.is_empty() {
        all = all.child(group_heading("Meetings", None, false, look));
        for m in &window.views.crew.meetings {
            let active = matches!(&window.views.chats_sub, ChatsSub::Meeting(id) if id == &m.id);
            let id = m.id.clone();
            let badge = if m.phase == "action_items" { "Done" } else { "Live" };
            all = all.child(
                nav_row(
                    &format!("col-meet-{}", m.id),
                    &icons::MEET,
                    &m.question,
                    Some(badge),
                    active,
                    look,
                )
                .on_press(move |w: &mut Window| w.views.chats_sub = ChatsSub::Meeting(id.clone())),
            );
        }
    }
    all = append_group_chats(all, window, look);
    all = all
        .child(group_heading("Start", None, false, look))
        .child(
            nav_row(
                "col-new-chat-row",
                &icons::PLUS,
                "New chat",
                None,
                matches!(window.views.chats_sub, ChatsSub::NewChat),
                look,
            )
            .on_press(|w: &mut Window| w.views.chats_sub = ChatsSub::NewChat),
        )
        .child(
            nav_row(
                "col-new-meet-row",
                &icons::MEET,
                "New meeting",
                None,
                matches!(window.views.chats_sub, ChatsSub::NewMeeting),
                look,
            )
            .on_press(|w: &mut Window| w.views.chats_sub = ChatsSub::NewMeeting),
        );
    col()
        .key("chats-col-list")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(all)
}

fn append_group_chats(mut all: El, window: &Window, look: &Look) -> El {
    all = all.child(group_heading("Groups", None, false, look));
    if window.views.crew.chats.is_empty() {
        return all.child(
            row()
                .px(8.0)
                .py(4.0)
                .child(text("No group chats yet").font(SMALL).color(look.mut_)),
        );
    }
    for c in &window.views.crew.chats {
        let active = matches!(&window.views.chats_sub, ChatsSub::Room(id) if id == &c.id);
        let id = c.id.clone();
        let count = (!c.messages.is_empty()).then(|| c.messages.len().to_string());
        all = all.child(
            nav_row(
                &format!("col-chat-{}", c.id),
                &icons::TALK,
                &c.title,
                count.as_deref(),
                active,
                look,
            )
            .on_press(move |w: &mut Window| w.views.chats_sub = ChatsSub::Room(id.clone())),
        );
    }
    all
}

/// Contextual sidebar list for the Extensions section.
pub fn ext_col(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    let top: [(&str, &Icon, &str, ExtSub); 3] = [
        ("ext-nav-market", &icons::GRID, "Marketplace", ExtSub::Marketplace),
        ("ext-nav-themes", &icons::LOOK, "Themes", ExtSub::Themes),
        ("ext-nav-own", &icons::WAND, "Your own look", ExtSub::OwnLook),
    ];
    for (k, sym, label, sub) in top {
        all = all.child(
            nav_row(k, sym, label, None, window.views.ext_sub == sub, look)
                .on_press(move |w: &mut Window| w.go_ext_sub(sub)),
        );
    }
    all = all.child(group_heading("Yours", None, false, look));
    let yours: [(&str, &Icon, &str, ExtSub); 4] = [
        ("ext-nav-plugins", &icons::STACK, "Plugins", ExtSub::Plugins),
        ("ext-nav-skills", &icons::BOLT, "Skills", ExtSub::Skills),
        ("ext-nav-servers", &icons::PLUG, "Servers", ExtSub::Servers),
        ("ext-nav-hooks", &icons::SHIELD, "Hooks", ExtSub::Hooks),
    ];
    for (k, sym, label, sub) in yours {
        all = all.child(
            nav_row(k, sym, label, None, window.views.ext_sub == sub, look)
                .on_press(move |w: &mut Window| w.go_ext_sub(sub)),
        );
    }
    col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(all)
}

/// Contextual sidebar list for Schedules.
pub fn schedules_col(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    all = all.child(group_heading("Scheduled", None, false, look));
    let mut any = false;
    for member in &window.views.crew.members {
        for sched in &member.schedules {
            any = true;
            let slug = member.slug.clone();
            all = all.child(
                nav_row(
                    &format!("col-sched-{}-{}", member.slug, sched.when),
                    &icons::CLOCK,
                    &sched.task,
                    Some(&sched.when),
                    false,
                    look,
                )
                .on_press(move |w: &mut Window| {
                    w.views.crew_sub = CrewSub::Member(slug.clone());
                    w.section = Section::Crew;
                }),
            );
        }
    }
    if !any {
        all = all.child(
            row()
                .px(8.0)
                .py(4.0)
                .child(text("No schedules yet").font(SMALL).color(look.mut_)),
        );
    }
    col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(all)
}

/// Contextual sidebar list for Vault.
pub fn vault_col(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    all = all.child(group_heading("From meetings", None, false, look));
    let decided: Vec<_> = window
        .views
        .crew
        .meetings
        .iter()
        .filter(|m| m.decision.is_some())
        .collect();
    if decided.is_empty() {
        all = all.child(
            row()
                .px(8.0)
                .py(4.0)
                .child(text("No saved decisions yet").font(SMALL).color(look.mut_)),
        );
    } else {
        for m in decided {
            let id = m.id.clone();
            all = all.child(
                nav_row(
                    &format!("vault-meet-{}", m.id),
                    &icons::MEET,
                    &m.question,
                    None,
                    false,
                    look,
                )
                .on_press(move |w: &mut Window| {
                    w.views.chats_sub = ChatsSub::Meeting(id.clone());
                    w.section = Section::Chats;
                }),
            );
        }
    }
    col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(all)
}

/// Contextual sidebar list for Needs You.
pub fn needs_col(window: &Window, look: &Look) -> El {
    let mut all = col().w_full().px(6.0).pb(12.0).gap(2.0);
    let (ses_wait, crew_wait, _) = window.needs_counts();
    all = all.child(group_heading("Needs you", Some(ses_wait + crew_wait), true, look));
    for ask in &window.views.crew_asks {
        all = all.child(nav_row(
            &format!("need-col-{}", ask.member),
            &icons::CREW,
            &ask.title,
            None,
            false,
            look,
        ));
    }
    for row_item in window.sessions.iter().filter(|r| r.standing == Standing::NeedsYou) {
        let id = row_item.id.clone();
        all = all.child(
            nav_row(
                &format!("need-ses-{}", row_item.id),
                &icons::CHAT,
                &row_item.title,
                Some(&row_item.ago),
                false,
                look,
            )
            .on_press(move |w: &mut Window, tx: &mut Tx| {
                w.section = Section::Sessions;
                w.show(&id, tx);
            }),
        );
    }
    col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(all)
}

fn group_heading(title: &str, count: Option<usize>, hot: bool, look: &Look) -> El {
    let mut r = row().w_full().pt(10.0).pb(4.0).px(8.0).center_y().child(
        text(title.to_owned())
            .font(SMALL)
            .color(if hot { look.ink } else { look.mut_ })
            .grow(1.0),
    );
    if let Some(n) = count {
        r = r.child(text(n.to_string()).font(SMALL).color(look.mut_));
    }
    r
}

fn nav_row(key: &str, sym: &'static Icon, label: &str, side_note: Option<&str>, active: bool, look: &Look) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .hover_fill(look.fill)
        .child(icon(sym, 16.0).color(if active { look.ink } else { look.mut_ }))
        .child(text(label.to_owned()).font(BODY).color(look.ink).truncate().grow(1.0));
    if let Some(note) = side_note {
        r = r.child(text(note.to_owned()).font(SMALL).color(look.mut_));
    }
    if active { r.fill(look.fill2) } else { r }
}
