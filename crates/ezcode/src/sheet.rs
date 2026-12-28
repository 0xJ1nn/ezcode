//! The conversation's sheet: its bar with the island, the light behind it, the conversation and the prompt box.

use rune::{Color, Cx, El, col, el, icon, row, text};

use crate::background::Clear;
use crate::look::{Look, MEDIUM, NUMBER, Theme, lies, ring};
use crate::parts::{button, icon_button};
use crate::session::Standing;
use crate::window::Window;
use crate::{conversation, dots, icons, prompt, sidebar};

/// The whole sheet.
pub fn sheet(window: &Window, cx: &mut Cx<Window>, look: &Look) -> El {
    let clear = keeps_clear(cx);
    let light = el().absolute(0.0, 0.0).w_full().h_full().fill(look.bg);
    let light = match window.background.shader(look, clear) {
        Some(shader) => light.shader(shader),
        None => light,
    };
    let above = col()
        .w_full()
        .h_full()
        .child(bar(window, cx, look))
        .child(conversation::flow(window, look));
    col()
        .key("sheet")
        .role("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(16.0)
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_rounded(16.0)
                .child(light),
        )
        .child(above.child(prompt::dock(window, look)))
}

/// Where the text and the prompt box lie, for the light to keep clear of.
fn keeps_clear(cx: &Cx<Window>) -> Clear {
    const NOWHERE: [f32; 4] = [-999.0, -999.0, -998.0, -998.0];
    let Some([left, top, ..]) = cx.layout("sheet") else {
        return Clear {
            text: NOWHERE,
            prompt: NOWHERE,
        };
    };
    let inside = |key: &str| {
        cx.layout(key)
            .map(|[x, y, w, h]| [x - left, y - top, x - left + w, y - top + h])
    };
    let text = inside("talk").map_or(NOWHERE, |[x, _, right, below]| {
        [x - 8.0, -999.0, right + 8.0, below + 12.0]
    });
    Clear {
        text,
        prompt: inside("prompt-box").unwrap_or(NOWHERE),
    }
}

fn bar(window: &Window, cx: &Cx<Window>, look: &Look) -> El {
    let left = row().grow(1.0).center_y();
    let left = if window.side {
        left
    } else {
        let show = icon_button("show-side", &icons::SIDE_LEFT, "Show sidebar", look.mut_, look)
            .on_press(|window: &mut Window| window.side = true);
        left.child(el().w(cx.titlebar_inset())).child(show)
    };
    let commit = button("commit", "Commit", look).child(icon(&icons::DOWN, 12.0).color(look.mut_));
    let panel = icon_button("panel", &icons::SIDE_RIGHT, "Show side panel", look.mut_, look);
    let right = row().grow(1.0).gap(8.0).center_y().justify_end();
    let right = right
        .child(commit.on_press(crate::parts::later))
        .child(panel.on_press(crate::parts::later));
    row()
        .window_drag()
        .h(56.0)
        .px(12.0)
        .center_y()
        .child(left)
        .child(island(window))
        .child(right)
}

/// Says which session this is, and that it is alive.
fn island(window: &Window) -> El {
    let look = Theme::Black.look();
    let quiet = Color::srgb(0xa0a0a8);
    let Some(session) = window.session() else { return el() };
    let mut inks = look.dots();
    inks.off = Color::srgb(0x38383d);
    let works = session.standing == Standing::Working;
    let sign = if works {
        dots::pulse(window.tick, inks)
    } else {
        sidebar::mark(session.standing, window.tick, &look)
    };
    let said = if works {
        window.working_for.clone()
    } else {
        session.standing.name().to_owned()
    };
    row()
        .key("island")
        .role("status")
        .label(format!("{}, {}", session.title, session.standing.name()))
        .h(36.0)
        .max_w(440.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .radius(18.0)
        .fill(Color::srgb(0x0e0e10))
        .box_shadow(ring(Color::WHITE.alpha(0.08)))
        .child(sign)
        .child(text(session.title.clone()).font(MEDIUM).color(look.ink).truncate())
        .child(text(said).font(NUMBER).color(quiet))
}
