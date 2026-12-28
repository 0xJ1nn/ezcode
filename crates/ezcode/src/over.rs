//! What opens over the whole window: one sheet at a time, with the window darker behind it.

use rune::{Anim, Color, Curve, Easing, El, Transition, el, row};

use crate::appearance;
use crate::look::Look;
use crate::window::Window;

/// A sheet that can be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// How the window looks.
    Appearance,
}

/// How a sheet opens: fast at first, then slower.
const OUT: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);

/// The sheet that is open, to lie over the whole window.
pub fn open(window: &Window, look: &Look) -> Option<El> {
    let over = window.over?;
    let (name, wide, all) = match over {
        Over::Appearance => ("Appearance", appearance::WIDE, appearance::sheet(window, look)),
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
        .modal(true, |window: &mut Window| window.over = None)
        .transition(Transition::scale(0.98).combined(Transition::opacity()))
        .transition_motion(Curve::tween(0.2, OUT), Anim::INSTANT);
    let veil = el()
        .key("veil")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(Color::BLACK.alpha(0.4))
        .transition(Transition::opacity())
        .transition_motion(Curve::tween(0.2, Easing::cubic(0.25, 0.1, 0.25, 1.0)), Anim::INSTANT);
    let place = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .px(16.0)
        .py(24.0)
        .center()
        .child(sheet);
    Some(
        el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .child(veil)
            .child(place),
    )
}
