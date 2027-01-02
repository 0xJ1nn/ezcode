//! New Crew Member live creation form backed by `CrewAsk::SaveMember` -> `ez_crew::save_member`.

use rune::{El, ScrollSpec, Tx, col, row, text, text_input};

use crate::crew_sprites::{SpriteKind, SpriteSize, figure};
use crate::crew_view::CrewSub;
use crate::icons;
use crate::look::{BODY, Look, MEDIUM, SMALL, head, lies, ring};
use crate::parts::{accent_button, body, icon_button, quiet_button};
use crate::window::Window;

/// Renders the New Member page with live 3D sprite preset preview and fields saved to `member.md`.
pub fn view(window: &Window, look: &Look) -> El {
    let back = icon_button("new-member-back", &icons::LEFT, "Back to Crew", look.mut_, look)
        .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview);
    let top = row()
        .h(56.0)
        .px(16.0)
        .center_y()
        .child(row().grow(1.0).child(back))
        .child(text("New member").font(MEDIUM).color(look.ink))
        .child(row().grow(1.0));
    let content = col()
        .w_full()
        .max_w(720.0)
        .px(28.0)
        .pb(32.0)
        .gap(16.0)
        .child(header_block(look))
        .child(look_picker(window, look))
        .child(fields(window, look))
        .child(footer(look));
    let scroll = col()
        .key("crew-new-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().items_center().child(content));
    col()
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

fn header_block(look: &Look) -> El {
    col()
        .gap(4.0)
        .child(
            text("Make a crew member")
                .font(head(24.0, 500.0, 32.0, -0.4))
                .color(look.ink)
                .role("heading"),
        )
        .child(body(
            "Saved as a real member.md in your project crew folder. Only the name is required.",
            look.mut_,
        ))
}

fn look_picker(window: &Window, look: &Look) -> El {
    let chosen = window.views.new_member.look;
    let preview = row().w_full().justify_center().py(8.0).child(figure(
        &window.sprites,
        chosen,
        SpriteSize::Hero,
        chosen.label(),
    ));
    let mut presets = row().gap(10.0).justify_center().role("radiogroup").label("Look preset");
    for kind in SpriteKind::PRESETS {
        let active = kind == chosen;
        let btn = col()
            .key(format!("preset-{}", kind.slug()))
            .role("radio")
            .label(kind.label())
            .checked(active)
            .focusable(true)
            .items_center()
            .padding(8.0)
            .gap(4.0)
            .radius(look.corner(10.0))
            .fill(if active { look.up } else { look.fill })
            .box_shadow(if active { ring(look.acc) } else { look.ring() })
            .child(figure(&window.sprites, kind, SpriteSize::Quest, kind.label()))
            .child(
                text(kind.label())
                    .font(SMALL)
                    .color(if active { look.ink } else { look.mut_ }),
            )
            .on_press(move |w: &mut Window| w.views.new_member.look = kind);
        presets = presets.child(btn);
    }
    col()
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(look.ring())
        .child(preview)
        .child(presets)
}

fn fields(window: &Window, look: &Look) -> El {
    let f = &window.views.new_member;
    col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(look.corner(12.0))
        .fill(look.up)
        .box_shadow(look.ring())
        .child(field_row(
            "Name",
            input("new-name", "Wren", &f.name, look, |w| &mut w.views.new_member.name),
            look,
        ))
        .child(field_row(
            "Role",
            input("new-role", "release-lead", &f.role, look, |w| {
                &mut w.views.new_member.role
            }),
            look,
        ))
        .child(field_row(
            "Does",
            input("new-does", "Reads new issues every morning", &f.does, look, |w| {
                &mut w.views.new_member.does
            }),
            look,
        ))
        .child(field_row(
            "Tags",
            input("new-tags", "release, quality", &f.tags, look, |w| {
                &mut w.views.new_member.tags
            }),
            look,
        ))
        .child(field_row(
            "Model",
            input("new-model", "anthropic/claude-sonnet", &f.model, look, |w| {
                &mut w.views.new_member.model
            }),
            look,
        ))
        .child(field_row(
            "Character",
            input("new-char", "Quick and exact. Two sentences.", &f.character, look, |w| {
                &mut w.views.new_member.character
            }),
            look,
        ))
        .child(schedule_row(f, look))
}

fn schedule_row(f: &crate::crew_view::MemberDraftForm, look: &Look) -> El {
    let inputs = row()
        .w_full()
        .gap(8.0)
        .child(input("new-when", "weekday 09:00", &f.schedule_when, look, |w| {
            &mut w.views.new_member.schedule_when
        }))
        .child(input("new-task", "Check changelog", &f.schedule_task, look, |w| {
            &mut w.views.new_member.schedule_task
        }));
    field_row("Schedule", inputs, look)
}

fn field_row(label: &'static str, control: El, look: &Look) -> El {
    row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(text(label).font(SMALL).color(look.mut_).w(96.0))
        .child(row().grow(1.0).min_w(0.0).child(control))
}

fn input(
    key: &'static str,
    placeholder: &'static str,
    value: &rune::TextEdit,
    look: &Look,
    on_edit: fn(&mut Window) -> &mut rune::TextEdit,
) -> El {
    row()
        .grow(1.0)
        .h(34.0)
        .px(10.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(look.fill)
        .child(
            text_input(value, BODY)
                .key(key)
                .label(placeholder)
                .placeholder(placeholder, look.mut_)
                .color(look.ink)
                .caret(look.acc, look.acc.alpha(0.32))
                .w_full()
                .on_edit(on_edit),
        )
}

fn footer(look: &Look) -> El {
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(body("Saved in .ez/crew/<slug>/member.md", look.mut_).grow(1.0))
        .child(
            quiet_button("cancel-new-member", "Cancel", look)
                .on_press(|w: &mut Window| w.views.crew_sub = CrewSub::Overview),
        )
        .child(
            accent_button("save-new-member", "Make them", look)
                .on_press(|w: &mut Window, tx: &mut Tx| w.save_new_member(tx)),
        )
}
