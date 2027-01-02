//! `Extensions -> Your own look`: pick a member and validate/register a custom look image via `ez-looks`.

use ez_protocol::{LooksAsk, UiAction};
use rune::{El, Tx, col, row, text, text_input};

use crate::look::{BODY, Look, SMALL, head};
use crate::parts::{accent_button, body};
use crate::window::Window;

/// Renders the Your Own Look custom file resolver form.
pub fn view(window: &Window, look: &Look) -> El {
    let form = &window.views.own_look;
    let name_in = input_box("own-look-name", "Look name", "studio-cat", &form.name, look, |w| {
        &mut w.views.own_look.name
    });
    let path_in = input_box(
        "own-look-path",
        "Image file path",
        "/path/to/avatar.png",
        &form.path,
        look,
        |w| &mut w.views.own_look.path,
    );
    let apply = accent_button("own-look-apply", "Validate and save look", look).on_press(submit_own_look);
    let mut wrap = col()
        .w_full()
        .max_w(720.0)
        .px(28.0)
        .py(16.0)
        .gap(14.0)
        .child(text("Your own look").font(head(24.0, 500.0, 32.0, -0.4)).color(look.ink))
        .child(
            body(
                "One PNG, JPEG, WebP, or GIF file is enough. Validated by ez-looks and kept inside your local packs folder.",
                look.mut_,
            )
            .wrap(),
        )
        .child(text("Look name").font(SMALL).color(look.mut_))
        .child(name_in)
        .child(text("Local image file path").font(SMALL).color(look.mut_))
        .child(path_in)
        .child(text("Assign to member (optional)").font(SMALL).color(look.mut_))
        .child(own_member_chips(window, look))
        .child(row().justify_end().child(apply));
    if let Some((msg, is_err)) = &form.status {
        wrap = wrap.child(
            row()
                .w_full()
                .padding(12.0)
                .radius(look.corner(10.0))
                .fill(look.up)
                .box_shadow(look.ring())
                .child(
                    text(msg.clone())
                        .font(BODY)
                        .color(if *is_err { look.del } else { look.add })
                        .wrap(),
                ),
        );
    }
    wrap
}

fn input_box(
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    val: &rune::TextEdit,
    look: &Look,
    on_edit: fn(&mut Window) -> &mut rune::TextEdit,
) -> El {
    row()
        .w_full()
        .padding(10.0)
        .radius(look.corner(8.0))
        .fill(look.fill)
        .child(
            text_input(val, BODY)
                .key(key)
                .label(label)
                .placeholder(hint, look.mut_)
                .color(look.ink)
                .caret(look.acc, look.acc.alpha(0.32))
                .w_full()
                .on_edit(on_edit),
        )
}

fn own_member_chips(window: &Window, look: &Look) -> El {
    let mut chips = row().w_full().gap(8.0).flex_wrap();
    for m in &window.views.crew.members {
        let selected = window.views.own_look.member.as_deref() == Some(m.slug.as_str());
        let slug = m.slug.clone();
        chips = chips.child(
            row()
                .key(format!("own-member-{}", m.slug))
                .role("radio")
                .label(m.name.clone())
                .checked(selected)
                .focusable(true)
                .h(32.0)
                .px(12.0)
                .center_y()
                .radius(look.corner(8.0))
                .fill(if selected { look.acc } else { look.fill })
                .child(
                    text(m.name.clone())
                        .font(SMALL)
                        .color(if selected { look.on_acc } else { look.ink }),
                )
                .on_press(move |w: &mut Window| w.views.own_look.member = Some(slug.clone())),
        );
    }
    chips
}

fn submit_own_look(w: &mut Window, tx: &mut Tx) {
    let slug = w.views.own_look.name.text.trim().to_owned();
    let file_path = w.views.own_look.path.text.trim().to_owned();
    if file_path.is_empty() {
        return w.say("Enter an image file path first.".to_owned(), true, tx);
    }
    let title = if slug.is_empty() {
        "Custom Look".to_owned()
    } else {
        slug.clone()
    };
    w.act(UiAction::Looks(
        w.active_folder(),
        LooksAsk::SetCustomLook {
            slug,
            title,
            file_path,
            member_slug: w.views.own_look.member.clone(),
        },
    ));
}
