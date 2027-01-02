//! Full-page Extensions workspace: Servers, Skills, Hooks, Themes, Your Own Look, Plugins, and Marketplace.

use rune::{El, ScrollSpec, Tx, col, icon, row, text};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::ExtSub;
use crate::extensions;
use crate::icons;
use crate::look::{Look, MEDIUM, SMALL, Theme, head, lies, ring};
use crate::own_look_page;
use crate::parts::{accent_button, body, icon_button, quiet_button};
use crate::style::{Behind, Style};
use crate::window::Window;

/// Renders the active Extensions sub-page inside the main sheet.
pub fn page(window: &Window, look: &Look) -> El {
    let (title, inner) = ext_content(window, look);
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
        .child(text(title).font(MEDIUM).color(look.ink))
        .child(row().grow(1.0));
    col()
        .key("ext-sheet")
        .role("main")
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
                .key("ext-page-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(col().w_full().items_center().child(inner)),
        )
}

fn ext_content(window: &Window, look: &Look) -> (&'static str, El) {
    match window.views.ext_sub {
        ExtSub::Servers => (
            "Servers",
            live_ext_wrap(
                "Servers",
                "Tools from elsewhere that ez can use through MCP.",
                extensions::servers_body(window, look),
                look,
            ),
        ),
        ExtSub::Skills => (
            "Skills",
            live_ext_wrap(
                "Skills",
                "Jobs that ez knows how to do. Open one when it fits or type /name.",
                extensions::skills_body(window, look),
                look,
            ),
        ),
        ExtSub::Hooks => (
            "Hooks",
            live_ext_wrap(
                "Hooks",
                "Commands of yours that run at fixed moments of a turn.",
                extensions::hooks_body(window, look),
                look,
            ),
        ),
        ExtSub::Themes => ("Themes", themes_view(window, look)),
        ExtSub::OwnLook => ("Your own look", own_look_page::view(window, look)),
        ExtSub::Plugins => ("Plugins", plugins_preview(look)),
        ExtSub::Marketplace => ("Marketplace", market_preview(window, look)),
    }
}

fn live_ext_wrap(title: &str, sub: &str, list: El, look: &Look) -> El {
    col()
        .w_full()
        .max_w(820.0)
        .px(28.0)
        .py(16.0)
        .gap(14.0)
        .child(
            col()
                .gap(4.0)
                .child(
                    text(title.to_owned())
                        .font(head(24.0, 500.0, 32.0, -0.4))
                        .color(look.ink),
                )
                .child(body(sub, look.mut_)),
        )
        .child(list)
}

fn themes_view(window: &Window, look: &Look) -> El {
    let header = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .child(text("Themes").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
                .child(body(
                    "How ez and your crew look. Mix colours, backgrounds, and look packs.",
                    look.mut_,
                )),
        )
        .child(
            quiet_button("themes-more-opts", "Appearance controls", look)
                .on_press(|w: &mut Window| w.open_appearance()),
        )
        .child(
            accent_button("themes-own", "Your own look", look).on_press(|w: &mut Window| w.go_ext_sub(ExtSub::OwnLook)),
        );
    col()
        .w_full()
        .max_w(860.0)
        .px(28.0)
        .py(16.0)
        .gap(16.0)
        .child(header)
        .child(text("App themes").font(MEDIUM).color(look.ink))
        .child(theme_cards(window, look))
        .child(text("Living background").font(MEDIUM).color(look.ink))
        .child(bg_chips(window, look))
        .child(crate::appearance::packs_section(window, look))
}

fn theme_cards(window: &Window, look: &Look) -> El {
    let mut theme_row = row().w_full().gap(10.0).flex_wrap();
    for theme in Theme::ALL {
        let active = window.style.theme == theme;
        let tlook = theme.look();
        theme_row = theme_row.child(
            col()
                .key(format!("ext-theme-{}", theme.name()))
                .role("radio")
                .label(theme.name())
                .checked(active)
                .focusable(true)
                .w(146.0)
                .padding(10.0)
                .gap(8.0)
                .radius(look.corner(12.0))
                .fill(look.up)
                .box_shadow(if active { ring(look.acc) } else { look.ring() })
                .child(
                    row()
                        .w_full()
                        .h(52.0)
                        .radius(look.corner(8.0))
                        .fill(tlook.bg)
                        .box_shadow(ring(tlook.hair))
                        .child(col().w(34.0).h_full().fill(tlook.side))
                        .child(
                            col()
                                .grow(1.0)
                                .padding(8.0)
                                .justify_end()
                                .child(row().w(36.0).h(10.0).radius(4.0).fill(tlook.acc)),
                        ),
                )
                .child(text(theme.name()).font(MEDIUM).color(look.ink))
                .on_press(move |w: &mut Window, tx: &mut Tx| w.restyle(Style { theme, ..w.style }, tx)),
        );
    }
    theme_row
}

fn bg_chips(window: &Window, look: &Look) -> El {
    let mut bg_row = row().w_full().gap(8.0).flex_wrap();
    for behind in Behind::all() {
        let active = window.style.behind == behind;
        bg_row = bg_row.child(
            row()
                .key(format!("ext-bg-{}", behind.name()))
                .role("radio")
                .label(behind.name())
                .checked(active)
                .focusable(true)
                .h(32.0)
                .px(12.0)
                .center_y()
                .radius(look.corner(8.0))
                .fill(if active { look.acc } else { look.fill })
                .child(
                    text(behind.name())
                        .font(SMALL)
                        .color(if active { look.on_acc } else { look.ink }),
                )
                .on_press(move |w: &mut Window, tx: &mut Tx| w.put_behind(behind, tx)),
        );
    }
    bg_row
}

fn plugins_preview(look: &Look) -> El {
    col()
        .w_full()
        .max_w(820.0)
        .px(28.0)
        .py(16.0)
        .gap(14.0)
        .child(text("Plugins").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
        .child(
            body(
                "Bundles of skills, MCP servers, hooks, and widgets installed together. Plugin bundling is planned.",
                look.mut_,
            )
            .wrap(),
        )
        .child(
            col()
                .w_full()
                .padding(28.0)
                .items_center()
                .gap(8.0)
                .radius(look.corner(12.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(icon(&icons::STACK, 28.0).color(look.mut_))
                .child(text("Planned — plugin bundles").font(MEDIUM).color(look.ink))
                .child(body("Use Skills, Servers, and Hooks in the sidebar today.", look.mut_)),
        )
}

fn market_preview(window: &Window, look: &Look) -> El {
    let cards: [(&str, &str, SpriteKind, &str); 3] = [
        (
            "Jelly",
            "Theme pack",
            SpriteKind::Iris,
            "Soft, clear, and friendly figures.",
        ),
        (
            "Release lead",
            "Member template",
            SpriteKind::Otto,
            "Tracks changelogs, tags, and checks.",
        ),
        (
            "Test runner",
            "Member template",
            SpriteKind::Moss,
            "Runs suites after changes and reports failures.",
        ),
    ];
    let mut row_el = row().w_full().gap(10.0);
    for (name, kind, sprite, desc) in cards {
        row_el = row_el.child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .padding(14.0)
                .gap(6.0)
                .radius(look.corner(12.0))
                .fill(look.up)
                .box_shadow(lies())
                .box_shadow(look.ring())
                .child(
                    row()
                        .w_full()
                        .justify_center()
                        .child(figure(&window.sprites, sprite, SpriteSize::Card, name)),
                )
                .child(text(name).font(MEDIUM).color(look.ink))
                .child(text(kind).font(SMALL).color(look.mut_))
                .child(body(desc, look.mut_).wrap()),
        );
    }
    col()
        .w_full()
        .max_w(860.0)
        .px(28.0)
        .py(16.0)
        .gap(14.0)
        .child(text("Marketplace").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
        .child(
            body(
                "Preview — community marketplace (ez-market) is planned. Everything shown below is a local preview.",
                look.mut_,
            )
            .wrap(),
        )
        .child(row_el)
}
