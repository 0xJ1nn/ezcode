//! The pictures of Home: fifty-one scenes in the ASCII language of the brand.
//!
//! Every scene is drawn from the same characters, from light to heavy, in the same light, and has exactly one part in
//! the accent colour, which stands for ez. A scene is a loop: its last frame leads back to its first.

mod arcade;
mod beings;
mod blocks;
mod canvas;
mod code_scenes;
mod code_text;
mod coding;
mod crew;
mod forms;
mod goals;
mod logo;
mod picture;
mod shape;
mod space;
mod starship;
mod table;
mod view;

use std::f64::consts::TAU;

use crate::loader::Frame;
use picture::{ASPECT, Extent};
pub use table::SCENES;
use view::{Eye, Solid, Spot, View};

/// How long a scene takes until it starts over.
pub const LOOP_MS: u64 = 12_000;
/// The frames of a loop; a scene moves on to the next one every tenth of a second.
pub const FRAMES: u64 = 120;
/// Fewer rows cannot show a scene.
pub const LEAST_ROWS: u16 = 5;

/// What a ray through a point of the picture meets, at a moment of the loop given as an angle.
type Rays = fn(f64) -> Box<dyn Fn(f64, f64) -> Option<Spot> + Sync>;

/// How a scene comes to its cells.
#[derive(Debug, Clone, Copy)]
enum Draw {
    /// An object that turns in the light.
    Solid(View, Solid),
    /// An object with code running over it.
    Written(View, Solid, fn(&mut Frame, f64)),
    /// A picture with a light of its own.
    Rays(Rays),
    /// Drawn cell by cell from the columns, the rows and the phase.
    Cells(fn(u16, u16, f64) -> Frame),
}

/// A picture of Home.
#[derive(Debug, Clone, Copy)]
pub struct Scene {
    /// Stable identifier such as `hole` or `wordmark`.
    pub id: &'static str,
    /// Human-readable name.
    pub label: &'static str,
    extent: Extent,
    draw: Draw,
}

/// The scene for a number drawn at random; every scene is as likely as any other.
pub fn pick(random: u64) -> &'static Scene {
    &SCENES[(random % SCENES.len() as u64) as usize]
}

impl Scene {
    /// The columns and rows the scene fills inside a box, or none when the box is too small for it.
    pub fn size(&self, width: u16, height: u16) -> (u16, u16) {
        let Extent {
            width: wide,
            height: high,
            ..
        } = self.extent;
        let rows = height.min((f64::from(width) * ASPECT * high / wide).floor() as u16);
        if rows < LEAST_ROWS {
            return (0, 0);
        }
        let cols = (f64::from(rows) * wide / high / ASPECT).ceil() as u16;
        (cols.min(width), rows)
    }

    /// Renders frame `number` of the loop at a size given by [`Scene::size`].
    pub fn frame(&self, number: u64, cols: u16, rows: u16) -> Frame {
        if cols == 0 || rows < LEAST_ROWS {
            return Frame::blank(cols, rows);
        }
        let phase = (number % FRAMES) as f64 / FRAMES as f64;
        let solid = |view: View, solid: Solid| {
            let eye = Eye::new(view, solid, phase * TAU);
            picture::draw(cols, rows, self.extent, |u, v| eye.look(u, v))
        };
        match self.draw {
            Draw::Solid(view, object) => solid(view, object),
            Draw::Written(view, object, write) => {
                let mut frame = solid(view, object);
                write(&mut frame, phase);
                frame
            }
            Draw::Rays(rays) => picture::draw(cols, rows, self.extent, rays(phase * TAU)),
            Draw::Cells(cells) => cells(cols, rows, phase),
        }
    }
}
