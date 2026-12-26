//! Every scene with its size and where it is seen from.

use super::picture::Extent;
use super::view::View;
use super::{Draw, Scene, chevron, space, starship};

/// Every scene.
pub static SCENES: [Scene; 4] = [
    scene(
        "hole",
        "Event horizon",
        [3.164, 1.653, -0.071, 0.024],
        Draw::Rays(space::hole),
    ),
    scene(
        "chevron",
        "Code prompt",
        [1.747, 2.314, -0.024, -0.024],
        Draw::Written(
            View {
                yaw: -0.3,
                pitch: 0.1,
                sway: 0.5,
            },
            chevron::chevron,
            chevron::fill_with_code,
        ),
    ),
    scene(
        "fighter",
        "Starship",
        [2.75, 1.55, -0.1, -0.03],
        Draw::Rays(starship::starship),
    ),
    scene("world", "Ringed world", [3.2, 1.72, 0.0, 0.0], Draw::Rays(space::world)),
];

const fn scene(id: &'static str, label: &'static str, [width, height, x, y]: [f64; 4], draw: Draw) -> Scene {
    Scene {
        id,
        label,
        extent: Extent { width, height, x, y },
        draw,
    }
}
