//! Every scene with its size and where it is seen from.

use std::f64::consts::PI;

use super::picture::Extent;
use super::view::View;
use super::{Draw, Scene, arcade, beings, blocks, code_scenes, coding, crew, forms, goals, logo, space, starship};

/// Every scene.
pub static SCENES: [Scene; 51] = [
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
        Draw::Written(View::sway(-0.3, 0.1, 0.5), coding::chevron, code_scenes::fill_with_code),
    ),
    scene(
        "icon",
        "ez",
        [2.739, 1.228, 0.0, -0.047],
        Draw::Solid(View::sway(-0.15, 0.1, 0.55), logo::icon),
    ),
    scene(
        "wordmark",
        "ezCODE",
        [3.117, 0.944, 0.0, 0.0],
        Draw::Written(View::sway(0.0, 0.07, 0.3), logo::wordmark, code_scenes::pass_code),
    ),
    scene(
        "fighter",
        "Starship",
        [2.75, 1.55, -0.1, -0.03],
        Draw::Rays(starship::starship),
    ),
    scene(
        "arcade",
        "Bug hunt",
        [2.1, 1.0, 0.0, 0.0],
        Draw::Cells(arcade::bug_hunt),
    ),
    scene(
        "river",
        "Code flow",
        [2.6, 1.0, 0.0, 0.0],
        Draw::Cells(code_scenes::river),
    ),
    scene(
        "rain",
        "Code rain",
        [2.3, 1.0, 0.0, 0.0],
        Draw::Cells(code_scenes::rain),
    ),
    scene(
        "tunnel",
        "Code tunnel",
        [2.3, 1.0, 0.0, 0.0],
        Draw::Cells(code_scenes::tunnel),
    ),
    scene("warp", "Hyperspace", [2.3, 1.0, 0.0, 0.0], Draw::Cells(space::warp)),
    scene(
        "blocks",
        "Last block",
        [1.12, 1.0, 0.0, 0.0],
        Draw::Cells(blocks::last_block),
    ),
    scene("world", "Ringed world", [3.2, 1.72, 0.0, 0.0], Draw::Rays(space::world)),
    scene(
        "prompt",
        "Prompt",
        [2.125, 1.936, -0.024, -0.024],
        Draw::Solid(View::sway(-0.35, 0.16, 0.5), coding::prompt),
    ),
    scene(
        "keys",
        "Keys",
        [3.4, 2.172, 0.0, -0.142],
        Draw::Solid(View::sway(0.0, 0.98, 0.16), coding::keys),
    ),
    scene(
        "braces",
        "Braces",
        [2.361, 2.314, 0.0, -0.024],
        Draw::Solid(View::sway(-0.2, 0.14, 0.5), coding::braces),
    ),
    scene(
        "branch",
        "Branch",
        [3.069, 1.889, 0.118, -0.047],
        Draw::Solid(View::sway(-0.2, 0.2, 0.5), coding::branch),
    ),
    scene(
        "windows",
        "Windows",
        [2.786, 2.125, 0.024, -0.024],
        Draw::Solid(View::sway(-0.42, 0.16, 0.3), coding::windows),
    ),
    scene(
        "chip",
        "Chip",
        [2.833, 2.172, 0.0, -0.094],
        Draw::Solid(View::sway(0.6, 0.86, 0.4), coding::chip),
    ),
    scene(
        "bug",
        "Bug",
        [2.928, 2.692, 0.0, -0.071],
        Draw::Solid(View::sway(PI, 1.12, 0.4), coding::bug),
    ),
    scene(
        "target",
        "Target",
        [2.503, 2.078, 0.213, 0.0],
        Draw::Solid(View::sway(0.55, 0.2, 0.28), goals::target),
    ),
    scene(
        "summit",
        "Summit",
        [3.4, 2.833, 0.0, 0.047],
        Draw::Solid(View::sway(0.3, 0.24, 0.5), goals::summit),
    ),
    scene(
        "trophy",
        "Trophy",
        [1.889, 2.361, 0.0, 0.189],
        Draw::Solid(View::sway(-0.2, 0.26, 0.5), goals::trophy),
    ),
    scene(
        "done",
        "Done",
        [2.267, 2.267, 0.0, 0.0],
        Draw::Solid(View::sway(-0.2, 0.12, 0.5), goals::done),
    ),
    scene(
        "ship",
        "Ship it",
        [1.842, 1.794, -0.118, -0.189],
        Draw::Solid(View::sway(0.25, -0.5, 0.5).roll(-0.85), goals::ship),
    ),
    scene(
        "puzzle",
        "Last piece",
        [2.314, 2.361, 0.165, 0.047],
        Draw::Solid(View::sway(-0.35, 0.3, 0.4), goals::puzzle),
    ),
    scene(
        "focus",
        "Focus",
        [2.975, 2.881, -0.024, -0.071],
        Draw::Solid(View::sway(0.1, 0.08, 0.42), goals::focus),
    ),
    scene(
        "crew",
        "Crew",
        [2.55, 2.078, 0.0, 0.142],
        Draw::Solid(View::sway(-0.15, 0.16, 0.45), crew::crew),
    ),
    scene(
        "robot",
        "Helper",
        [1.983, 2.55, 0.0, 0.047],
        Draw::Solid(View::sway(-0.25, 0.1, 0.55), crew::robot),
    ),
    scene(
        "builder",
        "Builder",
        [2.267, 1.747, 0.0, -0.307],
        Draw::Solid(View::sway(0.3, 0.24, 0.45), crew::builder),
    ),
    scene(
        "channel",
        "Crew channel",
        [2.644, 1.983, 0.0, -0.047],
        Draw::Solid(View::spin(0.0, 0.5), crew::channel),
    ),
    scene(
        "loop",
        "Loop",
        [2.55, 2.172, 0.0, -0.047],
        Draw::Solid(View::sway(0.0, 0.95, 0.3), crew::turns),
    ),
    scene(
        "brain",
        "Thinking",
        [2.031, 1.7, -0.024, -0.047],
        Draw::Solid(View::sway(0.75, 0.24, 0.5), crew::brain),
    ),
    scene(
        "gyro",
        "Gyroscope",
        [2.267, 2.267, 0.0, 0.0],
        Draw::Solid(View::sway(0.4, 0.3, 0.4), forms::gyro),
    ),
    scene(
        "knot",
        "Knot",
        [2.219, 2.031, 0.024, -0.024],
        Draw::Solid(View::sway(0.3, 1.05, 0.5), forms::knot),
    ),
    scene(
        "burst",
        "Burst",
        [2.125, 2.314, 0.024, -0.024],
        Draw::Solid(View::sway(-0.62, 0.46, 0.45), forms::burst),
    ),
    scene(
        "tesseract",
        "Tesseract",
        [2.456, 2.456, 0.0, -0.047],
        Draw::Solid(View::spin(0.35, 0.36), forms::tesseract),
    ),
    scene(
        "wave",
        "Wave",
        [2.928, 2.408, 0.0, -0.165],
        Draw::Solid(View::sway(0.7, 0.62, 0.25), forms::wave),
    ),
    scene(
        "helix",
        "Helix",
        [2.314, 2.833, 0.024, 0.0],
        Draw::Solid(View::spin(0.0, 0.12).roll(-0.5), forms::helix),
    ),
    scene(
        "twist",
        "Twist",
        [1.606, 1.747, 0.0, -0.024],
        Draw::Solid(View::sway(-0.6, 0.46, 0.4), forms::twist),
    ),
    scene(
        "mobius",
        "Endless loop",
        [2.503, 1.747, -0.024, -0.024],
        Draw::Solid(View::sway(0.3, 0.62, 0.45), forms::mobius),
    ),
    scene(
        "stairs",
        "Climb",
        [1.889, 2.786, 0.0, 0.071],
        Draw::Solid(View::spin(0.0, 0.42), goals::stairs),
    ),
    scene(
        "sponge",
        "Sponge",
        [1.983, 2.408, 0.0, 0.118],
        Draw::Solid(View::sway(-0.62, 0.44, 0.5), forms::sponge),
    ),
    scene(
        "gem",
        "Gem",
        [1.983, 1.417, 0.0, -0.094],
        Draw::Solid(View::spin(0.0, 0.42), forms::gem),
    ),
    scene(
        "planet",
        "Planet",
        [2.219, 1.322, 0.024, 0.0],
        Draw::Solid(View::spin(0.0, 0.3).tilt(0.42), forms::planet),
    ),
    scene(
        "skull",
        "Skull",
        [1.653, 1.936, 0.024, -0.024],
        Draw::Solid(View::sway(-0.25, 0.06, 0.5), beings::skull),
    ),
    scene(
        "astronaut",
        "Astronaut",
        [1.983, 2.456, 0.0, -0.283],
        Draw::Solid(View::sway(-0.3, 0.1, 0.55), beings::astronaut),
    ),
    scene(
        "jelly",
        "Jellyfish",
        [1.7, 2.314, 0.0, -0.118],
        Draw::Solid(View::spin(0.0, 0.1), beings::jelly),
    ),
    scene(
        "rocket",
        "Rocket",
        [1.653, 2.125, -0.165, -0.118],
        Draw::Solid(View::spin(0.5, 0.12).roll(-0.5), forms::rocket),
    ),
    scene(
        "computer",
        "First computer",
        [1.983, 1.842, 0.0, 0.024],
        Draw::Solid(View::sway(-0.4, 0.2, 0.45), coding::computer),
    ),
    scene(
        "crab",
        "Crab",
        [2.55, 1.842, 0.0, 0.071],
        Draw::Solid(View::sway(-0.25, 0.3, 0.5), beings::crab),
    ),
    scene(
        "cat",
        "Cat",
        [1.653, 2.125, 0.26, -0.024],
        Draw::Solid(View::sway(-0.3, 0.16, 0.55), beings::cat),
    ),
];

const fn scene(id: &'static str, label: &'static str, [width, height, x, y]: [f64; 4], draw: Draw) -> Scene {
    Scene {
        id,
        label,
        extent: Extent { width, height, x, y },
        draw,
    }
}
