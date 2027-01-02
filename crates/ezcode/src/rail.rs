//! Left icon rail (`48px`) and top bar (`280px` total sidebar) for unified section navigation.

use rune::{Current, El, Icon, Tx, col, el, icon, row, text};

use crate::crew_view::{ChatsSub, CrewSub, Section};
use crate::icons;
use crate::look::{Look, SMALL, SMALL_MEDIUM, blend, head, lies, ring};
use crate::parts::{body, icon_button, keys};
use crate::rail_lists;
use crate::sidebar;
use crate::window::Window;

/// Whole left sidebar: top bar (`code^ez` + collapse), 56px icon rail, and contextual column.
pub fn side(window: &Window, look: &Look) -> El {
    let hide = icon_button("hide-side", &icons::SIDE_LEFT, "Hide sidebar", look.mut_, look)
        .on_press(|w: &mut Window| w.side = false);
    let left_pad = if cfg!(target_os = "macos") { 68.0 } else { 8.0 };
    let bar = row()
        .window_drag()
        .h(48.0)
        .pl(left_pad)
        .pr(12.0)
        .center_y()
        .child(wordmark(look))
        .child(el().grow(1.0))
        .child(hide);
    let content = row()
        .grow(1.0)
        .min_h(0.0)
        .child(icon_rail(window, look))
        .child(context_column(window, look));
    col()
        .key("side")
        .role("complementary")
        .label("Sidebar")
        .w(280.0)
        .h_full()
        .child(bar)
        .child(content)
}

fn wordmark(look: &Look) -> El {
    let code = text("code").font(head(20.0, 500.0, 22.0, -0.6)).color(look.ink);
    let ez = text("ez")
        .font(head(8.8, 600.0, 9.0, 0.0))
        .color(look.acc)
        .absolute(45.0, -1.0);
    row()
        .h(24.0)
        .pr(16.0)
        .center_y()
        .role("img")
        .label("ezCODE")
        .child(el().child(code).child(ez))
}

fn icon_rail(window: &Window, look: &Look) -> El {
    let (ses_wait, crew_wait, chat_wait) = window.needs_counts();
    let total_wait = ses_wait + crew_wait + chat_wait;
    let mut rail = col()
        .key("rail")
        .role("navigation")
        .label("Sections")
        .w(48.0)
        .h_full()
        .items_center()
        .pt(4.0)
        .pb(8.0)
        .gap(4.0);
    let items: [(&'static str, &'static str, &'static Icon, Section, usize); 6] = [
        ("rail-sessions", "Sessions", &icons::STACK, Section::Sessions, ses_wait),
        ("go-Crew", "Crew", &icons::CREW, Section::Crew, crew_wait),
        ("rail-chats", "Chats", &icons::TALK, Section::Chats, chat_wait),
        ("go-Extensions", "Extensions", &icons::PLUG, Section::Extensions, 0),
        ("rail-schedules", "Schedules", &icons::CLOCK, Section::Schedules, 0),
        ("rail-vault", "Vault", &icons::BOOK, Section::Vault, 0),
    ];
    for (key, name, sym, sect, count) in items {
        let btn = rail_button(key, name, sym, window.section == sect, count, look)
            .on_press(move |w: &mut Window| w.go_section(sect));
        rail = rail.child(btn);
    }
    let bell = rail_button(
        "rail-needs",
        "Needs you",
        &icons::BELL,
        window.section == Section::NeedsYou,
        total_wait,
        look,
    )
    .on_press(|w: &mut Window| w.go_section(Section::NeedsYou));
    let gear = rail_button("appearance", "Appearance", &icons::GEAR, false, 0, look)
        .on_press(|w: &mut Window| w.open_appearance());
    rail.child(el().grow(1.0))
        .child(bell)
        .child(gear)
        .child(monogram(window, look))
}

fn rail_button(
    key: &'static str,
    name: &'static str,
    sym: &'static Icon,
    active: bool,
    count: usize,
    look: &Look,
) -> El {
    let label = if count > 0 {
        format!("{name}, {count} waiting")
    } else {
        name.to_owned()
    };
    let mut btn = row()
        .key(key)
        .role("button")
        .label(label)
        .help(name)
        .focusable(true)
        .size(40.0, 40.0)
        .center()
        .radius(look.corner(12.0))
        .hover_fill(look.fill)
        .child(icon(sym, 20.0).color(if active { look.ink } else { look.mut_ }));
    if active {
        btn = btn
            .current(Current::Page)
            .fill(look.up)
            .box_shadow(lies())
            .box_shadow(look.ring());
    }
    if count > 0 {
        let badge = row()
            .absolute(23.0, 0.0)
            .min_w(16.0)
            .h(16.0)
            .px(4.0)
            .center()
            .radius(8.0)
            .fill(look.acc)
            .box_shadow(rune::Shadow {
                spread: 2.0,
                ..ring(look.side)
            })
            .child(text(count.to_string()).font(SMALL_MEDIUM).color(look.on_acc));
        btn = btn.child(badge);
    }
    btn
}

fn monogram(window: &Window, look: &Look) -> El {
    let initials: String = window
        .name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    let initials = if initials.is_empty() { "EZ".to_owned() } else { initials };
    row()
        .size(40.0, 40.0)
        .center()
        .role("img")
        .label(if window.name.is_empty() {
            "You".to_owned()
        } else {
            window.name.clone()
        })
        .child(
            row()
                .size(28.0, 28.0)
                .center()
                .radius(14.0)
                .fill(look.fill2)
                .child(text(initials).font(SMALL_MEDIUM).color(look.ink)),
        )
}

fn context_column(window: &Window, look: &Look) -> El {
    let srch_fill = if look.dark {
        look.fill
    } else {
        blend(look.side, look.ink, 0.06)
    };
    let search = row()
        .key("go-Search")
        .role("button")
        .label("Search")
        .focusable(true)
        .h(32.0)
        .mx(8.0)
        .mt(4.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(srch_fill)
        .hover_fill(look.fill2)
        .child(icon(&icons::FIND, 15.0).color(look.mut_))
        .child(body("Search", look.mut_).grow(1.0))
        .child(text(keys('K')).font(SMALL).color(look.mut_))
        .on_press(|w: &mut Window| w.open_find());
    let (title, add_btn) = section_header(window, look);
    let mut head_row = row().h(40.0).mt(6.0).pl(12.0).pr(8.0).center_y().child(
        text(title)
            .font(head(16.0, 500.0, 22.0, -0.15))
            .color(look.ink)
            .role("heading")
            .grow(1.0),
    );
    if let Some(btn) = add_btn {
        head_row = head_row.child(btn);
    }
    let list_el = match window.section {
        Section::Sessions => col()
            .grow(1.0)
            .min_h(0.0)
            .child(sidebar::projects_bar(window, look))
            .child(sidebar::session_list(window, look)),
        Section::Crew => rail_lists::crew_col(window, look),
        Section::Chats => rail_lists::chats_col(window, look),
        Section::Extensions => rail_lists::ext_col(window, look),
        Section::Schedules => rail_lists::schedules_col(window, look),
        Section::Vault => rail_lists::vault_col(window, look),
        Section::NeedsYou => rail_lists::needs_col(window, look),
    };
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pl(2.0)
        .child(search)
        .child(head_row)
        .child(list_el)
}

fn section_header(window: &Window, look: &Look) -> (&'static str, Option<El>) {
    match window.section {
        Section::Sessions => (
            "Sessions",
            Some(
                icon_button("go-New session", &icons::PLUS, "New session", look.mut_, look)
                    .on_press(|w: &mut Window, tx: &mut Tx| w.new_session(tx)),
            ),
        ),
        Section::Crew => (
            "Crew",
            Some(
                icon_button("col-new-member", &icons::PLUS, "New member", look.mut_, look)
                    .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::NewMember),
            ),
        ),
        Section::Chats => (
            "Chats",
            Some(
                icon_button("col-new-chat", &icons::PLUS, "New chat or meeting", look.mut_, look)
                    .on_press(|w: &mut Window| w.views.chats_sub = ChatsSub::NewChat),
            ),
        ),
        Section::Extensions => ("Extensions", None),
        Section::Schedules => ("Schedules", None),
        Section::Vault => ("Vault", None),
        Section::NeedsYou => ("Needs you", None),
    }
}
