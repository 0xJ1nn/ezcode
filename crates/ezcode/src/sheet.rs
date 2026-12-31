//! The conversation's sheet: its bar with the island, the light behind it, the conversation and the prompt box.

use rune::{Color, Cx, El, col, el, row, text};

use crate::background::Clear;
use crate::look::{Look, MEDIUM, NUMBER, Theme, lies, ring};
use crate::parts::icon_button;
use crate::session::Standing;
use crate::times::running;
use crate::window::Window;
use crate::{commit, conversation, dots, home, icons, prompt, sidebar};

/// From the edge of the window to the last button of the bar.
const EDGE: f32 = 20.0;

/// The whole sheet.
pub fn sheet(window: &Window, cx: &mut Cx<Window>, look: &Look) -> El {
    let clear = keeps_clear(cx);
    let light = el().absolute(0.0, 0.0).w_full().h_full().fill(look.bg);
    let home = window.shown.is_none();
    let strength = if home { 0.34 } else { 0.28 };
    let light = match window.background.shader(look, clear, strength) {
        Some(shader) => light.shader(shader),
        None => light,
    };
    let above = col().w_full().h_full().child(bar(window, cx, look));
    let above = if home {
        above.child(home::home(window, look))
    } else {
        above
            .child(conversation::flow(window, look))
            .child(prompt::dock(window, look))
    };
    col()
        .key("sheet")
        .role("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .radius(look.corner(16.0))
        .fill(look.bg)
        .box_shadow(lies())
        .box_shadow(look.ring())
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_rounded(look.corner(16.0))
                .child(light),
        )
        .child(above)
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
    let talk = inside("talk").map(|[x, _, right, below]| [x - 8.0, -999.0, right + 8.0, below + 12.0]);
    let hello = || inside("hello").map(|[x, y, right, below]| [x - 8.0, y - 8.0, right + 8.0, below + 12.0]);
    let text = talk.or_else(hello).unwrap_or(NOWHERE);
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
    let right = row().grow(1.0).gap(8.0).center_y().justify_end();
    let bar = row()
        .window_drag()
        .h(56.0)
        .px(12.0)
        .center_y()
        .child(left)
        .child(if window.shown.is_none() {
            text("New session").font(MEDIUM).color(look.ink)
        } else {
            island(window)
        });
    let (name, ink) = if window.shows_panel() {
        ("Hide side panel", look.ink)
    } else {
        ("Show side panel", look.mut_)
    };
    let panel =
        icon_button("panel", &icons::SIDE_RIGHT, name, ink, look).on_press(|window: &mut Window| window.turn_panel());
    let right = match commit::commit(window, look) {
        Some(commit) => right.child(commit),
        None => right,
    };
    let right = right.child(panel);
    // Windows and some Linux desktops lay their window buttons over this corner. With the side panel open they lie on it.
    let taken = cx.chrome_insets().trailing;
    if window.shows_panel() || taken <= EDGE {
        return bar.child(right);
    }
    bar.child(right.child(el().w(taken - EDGE)))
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
    // The panel has the same clock, only larger.
    let said = if works && window.shows_panel() {
        String::new()
    } else if works {
        window
            .tale
            .since
            .map_or_else(String::new, |since| running(window.seconds - since))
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
