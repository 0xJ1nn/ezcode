//! The app: its window, its fonts, and how the two sides lie on the desk.

use rune::{Anim, App, AppSpec, Curve, Cx, Easing, El, FontSmoothing, Titlebar, Transition, el, row, text};

use crate::crew_view::Section;
use crate::look::{BODY, FAMILIES, FONTS, Look};
use crate::window::Window;
use crate::{chats_page, crew_page, ext_page, menu, over, panel, schedules_page, sheet, sidebar};

/// A named change to the first state, for a picture without a window.
pub type Scene = (&'static str, fn(&mut Window));

/// The width from which the panel has a place of its own.
const ROOMY: f32 = 1180.0;

/// The app with its first state. It draws its own title bar, so the sheets reach the top of the window.
pub fn app(first: fn() -> Window, scenes: &'static [Scene]) -> App<Window> {
    from(first, scenes, |_| {})
}

/// The app with more said about it.
pub fn from(first: fn() -> Window, scenes: &'static [Scene], more: impl FnOnce(&mut AppSpec<Window>)) -> App<Window> {
    let mut spec = AppSpec::new("ezCODE", (1440.0, 900.0), first, view);
    spec.scenes = scenes;
    spec.fonts = FONTS;
    spec.families = FAMILIES;
    spec.poll = Some(Window::step);
    spec.on_key = Some(Window::key);
    more(&mut spec);
    // Elsewhere the window buttons are as tall as the titlebar, and must not reach the cards of the side panel.
    let tall = if cfg!(target_os = "macos") { 64.0 } else { 48.0 };
    let app = App::new(spec).titlebar(Titlebar::new(tall).traffic_lights(24.0, 26.0));
    // The type of the design is drawn without the weight macOS adds to it.
    if cfg!(target_os = "macos") {
        app.font_smoothing(FontSmoothing::Off)
    } else {
        app
    }
}

/// Draws the window.
fn view(window: &Window, cx: &mut Cx<Window>) -> El {
    window.still.set(cx.is_reduced_motion());
    cx.zoom(f32::from(window.style.zoom) / 100.0);
    let (look, side) = (window.style.look(), window.style.side());
    // The first picture is drawn before anything was laid out: it is as wide as the window opens.
    let roomy = cx.layout("desk").is_none_or(|[_, _, wide, _]| wide > ROOMY);
    window.roomy.set(roomy);
    let desk = row()
        .key("desk")
        .w_full()
        .h_full()
        .padding(8.0)
        .gap(8.0)
        .fill(side.side);
    let desk = if window.side {
        desk.child(sidebar::side(window, &side))
    } else {
        desk
    };
    let desk = match window.section {
        Section::Sessions => {
            let desk = desk.child(sheet::sheet(window, cx, &look));
            if window.shows_panel() {
                desk.child(panel::panel(window, roomy, &side, &look))
            } else {
                desk
            }
        }
        Section::Crew => desk.child(crew_page::page(window, &look)),
        Section::Chats => desk.child(chats_page::page(window, &look)),
        Section::Extensions => desk.child(ext_page::page(window, &look)),
        Section::Schedules => desk.child(schedules_page::schedules_page(window, &look)),
        Section::Vault => desk.child(schedules_page::vault_page(window, &look)),
        Section::NeedsYou => desk.child(schedules_page::needs_page(window, &look)),
    };
    let desk = match menu::open(
        window,
        if window.menu == Some(menu::Menu::Only) {
            &side
        } else {
            &look
        },
    ) {
        Some(menu) => desk.child(menu),
        None => desk,
    };
    let desk = match over::open(window, &look) {
        Some(over) => desk.child(over),
        None => desk,
    };
    match &window.toast {
        Some((words, bad, _)) => desk.child(toast(words, *bad, &look)),
        None => desk,
    }
}

/// A short message over the middle of the window.
fn toast(words: &str, bad: bool, look: &Look) -> El {
    let rises = Transition::offset(0.0, 8.0).combined(Transition::opacity());
    let sheet = row()
        .key("toast")
        .role(if bad { "alert" } else { "status" })
        .label(words.to_owned())
        .h(36.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .radius(look.corner(8.0))
        .fill(look.ink)
        .child(text(words.to_owned()).font(BODY).color(look.bg).truncate())
        .transition(rises)
        .transition_motion(Curve::tween(0.2, Easing::cubic(0.23, 1.0, 0.32, 1.0)), Anim::INSTANT);
    let place = row().w_full().justify_center().px(24.0).child(sheet);
    el().pin(Some(0.0), None, Some(0.0), Some(120.0)).child(place)
}
