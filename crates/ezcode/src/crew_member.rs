//! One Crew member view: conversation in the middle and right info card (Role, Tags, Character, Schedules, Rights, Model, Look).

use ez_protocol::{CrewMemberRow, SessionAction, UiAction, new_session_id};
use rune::{El, ScrollSpec, Tx, col, el, icon, row, text, text_input};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::{CrewSub, Section};
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head, lies};
use crate::parts::{accent_button, body, icon_button, quiet_button};
use crate::window::Window;

/// Renders the full One Member view (middle conversation + right info panel).
pub fn view(window: &Window, slug: &str, look: &Look) -> El {
    let Some(member) = window.views.crew.members.iter().find(|m| m.slug == slug) else {
        return col()
            .w_full()
            .grow(1.0)
            .center()
            .gap(12.0)
            .child(body("Crew member not found.", look.mut_))
            .child(
                quiet_button("back-crew", "Back to Crew", look)
                    .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview),
            );
    };
    let sprite = SpriteKind::for_member(&member.slug, member.look.as_deref());
    let middle = middle_pane(window, member, sprite, look);
    let side = info_panel(window, member, sprite, look);
    row().w_full().grow(1.0).min_h(0.0).gap(8.0).child(middle).child(side)
}

fn middle_pane(window: &Window, member: &CrewMemberRow, sprite: SpriteKind, look: &Look) -> El {
    let back = icon_button("member-back", &icons::LEFT, "Back to Crew", look.mut_, look)
        .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview);
    let island = row()
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .radius(18.0)
        .fill(look.up)
        .box_shadow(look.ring())
        .child(figure(&window.sprites, sprite, SpriteSize::Tiny, &member.name))
        .child(text(member.name.clone()).font(MEDIUM).color(look.ink))
        .child(text(member.status.clone()).font(SMALL).color(look.mut_));
    let bar = row()
        .h(56.0)
        .px(16.0)
        .center_y()
        .child(row().grow(1.0).child(back))
        .child(island)
        .child(row().grow(1.0));
    let flow = col()
        .key(format!("member-flow-{}", member.slug))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().items_center().child(member_intro(member, look)));
    let dock = col()
        .w_full()
        .items_center()
        .child(member_composer(window, member, look));
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(bar)
        .child(flow)
        .child(dock)
}

fn member_intro(member: &CrewMemberRow, look: &Look) -> El {
    let role = member
        .role_title
        .as_deref()
        .or(member.role.as_deref())
        .unwrap_or("Crew member");
    let mut box_el = col().w_full().max_w(720.0).px(24.0).py(20.0).gap(14.0).child(
        col()
            .w_full()
            .padding(16.0)
            .gap(6.0)
            .radius(look.corner(12.0))
            .fill(look.up)
            .box_shadow(look.ring())
            .child(
                text(format!("{} \u{00b7} {role}", member.name))
                    .font(MEDIUM)
                    .color(look.ink),
            )
            .child(
                body(
                    if member.does.is_empty() {
                        "Ready to work with you on this project."
                    } else {
                        &member.does
                    },
                    look.mut_,
                )
                .wrap(),
            ),
    );
    if !member.character.is_empty() {
        box_el = box_el.child(
            col()
                .w_full()
                .padding(14.0)
                .gap(4.0)
                .radius(look.corner(12.0))
                .fill(look.fill)
                .child(text("Working style").font(SMALL).color(look.mut_))
                .child(body(member.character.clone(), look.ink).wrap()),
        );
    }
    box_el
}

fn member_composer(window: &Window, member: &CrewMemberRow, look: &Look) -> El {
    let slug = member.slug.clone();
    let name = member.name.clone();
    let input = text_input(&window.views.chats_form.message, BODY)
        .key("member-prompt")
        .label(format!("Write to {name}"))
        .placeholder(format!("Write to {name}\u{2026}"), look.mut_)
        .color(look.ink)
        .caret(look.acc, look.acc.alpha(0.32))
        .grow(1.0)
        .on_edit(|w: &mut Window| &mut w.views.chats_form.message);
    let send = accent_button("member-send", "Start session", look).on_press(move |w: &mut Window, tx: &mut Tx| {
        let prompt = w.views.chats_form.message.text.trim().to_owned();
        let text = if prompt.is_empty() {
            format!("@{slug} check the current project status.")
        } else {
            format!("@{slug} {prompt}")
        };
        w.views.chats_form.message = rune::TextEdit::default();
        if w.live.is_some() {
            let sid = new_session_id();
            let folder = w.active_folder();
            w.act(UiAction::Begin(sid.clone(), folder));
            w.act(UiAction::Session(sid.clone(), SessionAction::Prompt(text)));
            w.section = Section::Sessions;
            w.show(&sid, tx);
        } else {
            w.section = Section::Sessions;
            w.speak(text, tx);
        }
    });
    row().w_full().max_w(720.0).px(24.0).pb(20.0).child(
        row()
            .w_full()
            .padding(10.0)
            .gap(10.0)
            .center_y()
            .radius(look.corner(14.0))
            .fill(look.up)
            .box_shadow(look.ring())
            .child(input)
            .child(send),
    )
}

fn info_panel(window: &Window, member: &CrewMemberRow, sprite: SpriteKind, look: &Look) -> El {
    let char_body = if member.character.is_empty() {
        body("No character instructions yet.", look.mut_)
    } else {
        body(member.character.clone(), look.ink).wrap()
    };
    let cards = col()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .child(hero_card(window, member, sprite, look))
        .child(card("Character", &icons::NOTE, char_body, look))
        .child(schedules_card(member, look))
        .child(rights_card(member, look))
        .child(look_card(member, look));
    col()
        .w(372.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.up)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(
            row()
                .h(56.0)
                .px(16.0)
                .center_y()
                .child(text("About").font(MEDIUM).color(look.ink).grow(1.0))
                .child(text(format!("@{}", member.slug)).font(SMALL).color(look.mut_)),
        )
        .child(
            col()
                .key("member-info-scroll")
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(cards),
        )
}

fn hero_card(window: &Window, member: &CrewMemberRow, sprite: SpriteKind, look: &Look) -> El {
    let role = member
        .role_title
        .as_deref()
        .or(member.role.as_deref())
        .unwrap_or("No role");
    row()
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .center_y()
        .radius(look.corner(12.0))
        .fill(look.bg)
        .box_shadow(look.ring())
        .child(figure(&window.sprites, sprite, SpriteSize::Hero, &member.name))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(member.name.clone())
                        .font(head(20.0, 500.0, 26.0, -0.2))
                        .color(look.ink),
                )
                .child(text(role.to_owned()).font(MEDIUM).color(look.ink))
                .child(body(member.does.clone(), look.mut_).wrap())
                .child(tags_row(&member.tags, look))
                .child(
                    text(member.model.clone().unwrap_or_else(|| "Default model".to_owned()))
                        .font(SMALL)
                        .color(look.mut_),
                ),
        )
}

fn card(title: &'static str, sym: &'static rune::Icon, inner: El, look: &Look) -> El {
    col()
        .w_full()
        .padding(14.0)
        .gap(8.0)
        .radius(look.corner(12.0))
        .fill(look.bg)
        .box_shadow(look.ring())
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(sym, 14.0).color(look.mut_))
                .child(text(title).font(MEDIUM).color(look.ink)),
        )
        .child(inner)
}

fn tags_row(tags: &[String], look: &Look) -> El {
    let mut r = row().gap(6.0).flex_wrap();
    for tag in tags {
        let t = tag.clone();
        r = r.child(
            row()
                .px(8.0)
                .h(22.0)
                .center_y()
                .radius(11.0)
                .fill(look.fill)
                .child(text(format!("#{tag}")).font(SMALL).color(look.ink))
                .on_press(move |w: &mut Window| w.views.crew_sub = CrewSub::Tag(t.clone())),
        );
    }
    r
}

fn schedules_card(member: &CrewMemberRow, look: &Look) -> El {
    if member.schedules.is_empty() {
        return card("Schedules", &icons::CLOCK, body("Runs when you ask.", look.mut_), look);
    }
    let mut list = col().gap(6.0);
    for sched in &member.schedules {
        list = list.child(
            row()
                .w_full()
                .gap(8.0)
                .child(text(sched.when.clone()).font(SMALL).color(look.ink).grow(1.0))
                .child(text(sched.task.clone()).font(SMALL).color(look.mut_).truncate()),
        );
    }
    card("Schedules", &icons::CLOCK, list, look)
}

fn rights_card(member: &CrewMemberRow, look: &Look) -> El {
    let allow = if member.allow.is_empty() {
        "Asks first".to_owned()
    } else {
        member.allow.join(", ")
    };
    let deny = if member.deny.is_empty() {
        "None".to_owned()
    } else {
        member.deny.join(", ")
    };
    let inner = col()
        .gap(4.0)
        .child(
            row()
                .gap(8.0)
                .child(text("Alone").font(SMALL).color(look.mut_).w(56.0))
                .child(text(allow).font(SMALL).color(look.ink)),
        )
        .child(
            row()
                .gap(8.0)
                .child(text("Never").font(SMALL).color(look.mut_).w(56.0))
                .child(text(deny).font(SMALL).color(look.ink)),
        );
    card("Rights", &icons::SHIELD, inner, look)
}

fn look_card(member: &CrewMemberRow, look: &Look) -> El {
    let current = member.look.clone().unwrap_or_else(|| format!("jelly/{}", member.slug));
    let inner = row()
        .w_full()
        .center_y()
        .child(body(current, look.ink).grow(1.0))
        .child(el().w(8.0))
        .child(
            quiet_button("member-change-look", "Your own look", look)
                .on_press(|w: &mut Window| w.go_ext_sub(crate::crew_view::ExtSub::OwnLook)),
        );
    card("Look", &icons::LOOK, inner, look)
}
