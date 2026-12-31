//! What opens over the whole window: one sheet at a time, with the window darker behind it.

use rune::{Anim, Color, Curve, Easing, El, Transition, col, el};

use crate::look::Look;
use crate::window::Window;
use crate::{appearance, crew_view, extensions, find, providers, widgets};

/// A sheet that can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// How the window looks.
    Appearance,
    /// Crew members.
    Crew,
    /// MCP servers, skills, and hooks.
    Extensions,
    /// A session or a command by its name.
    Find,
    /// The providers, and the form of one.
    Providers,
    /// The cards for the side panel.
    Widgets,
}

/// How a sheet opens: fast at first, then slower.
const OUT: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);

/// The sheet that is open, to lie over the whole window.
pub fn open(window: &Window, look: &Look) -> Option<El> {
    let over = window.over?;
    let (name, wide, all) = match over {
        Over::Appearance => ("Appearance", appearance::WIDE, appearance::sheet(window, look)),
        Over::Crew => ("Crew", crew_view::WIDE, crew_view::sheet(window, look)),
        Over::Extensions => ("Extensions", extensions::WIDE, extensions::sheet(window, look)),
        Over::Find => ("Search", find::WIDE, find::sheet(window, look)),
        Over::Providers => ("Providers", providers::WIDE, providers::sheet(window, look)),
        Over::Widgets => ("Widgets", widgets::WIDE, widgets::sheet(window, look)),
    };
    let [near, far] = look.floats();
    let sheet = all
        .key("over")
        .role("dialog")
        .label(name)
        .w(wide)
        .shrink()
        .max_h_frac(1.0)
        .radius(look.corner(16.0))
        .fill(look.up)
        .box_shadow(far)
        .box_shadow(near)
        .box_shadow(look.ring())
        .modal(true, |window: &mut Window| window.over = None);
    let veil = el()
        .key("veil")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.4))
        .transition(Transition::opacity())
        .transition_motion(Curve::tween(0.2, Easing::cubic(0.25, 0.1, 0.25, 1.0)), Anim::INSTANT);
    let place = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .px(16.0)
        .items_center();
    let place = match over {
        Over::Appearance | Over::Crew | Over::Extensions | Over::Providers | Over::Widgets => {
            let opens = Transition::scale(0.98).combined(Transition::opacity());
            let sheet = sheet
                .transition(opens)
                .transition_motion(Curve::tween(0.2, OUT), Anim::INSTANT);
            place.py(24.0).justify_center().child(sheet)
        }
        // It is there at once, at the same height whatever it finds.
        Over::Find => place.child(el().h_frac(0.16)).child(sheet),
    };
    Some(
        el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .child(veil)
            .child(place),
    )
}
