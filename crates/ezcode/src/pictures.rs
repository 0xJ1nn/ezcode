//! The pictures on the cards. The light in them falls off from the present into the past.

use std::f32::consts::PI;

use rune::{Color, El, LineCap, Path, Shadow, Shape, ShapeGradient, canvas, canvas_with, el, row};

use crate::look::{Look, below, blend};
use crate::session::Changed;

/// The size of the arc.
const ARC: [f32; 2] = [120.0, 62.0];
/// The middle of its circle, the radius, and the width of its line.
const MIDDLE: [f32; 2] = [60.0, 58.0];
const RADIUS: f32 = 52.0;
const LINE: f32 = 8.0;
/// How far the light around it is blurred.
const BLUR: f32 = 5.0;

/// What the light of a picture falls off to.
fn low(look: &Look) -> Color {
    blend(look.bg, look.acc, 0.22)
}

/// What a picture throws around itself.
fn halo(look: &Look) -> Color {
    look.acc.alpha(0.34)
}

/// The line inside the edge of something small.
fn edge(color: Color) -> Shadow {
    Shadow {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 1.5,
        color,
        inset: true,
    }
}

/// A place that is worked on: lit at its edge and around it.
pub fn at_work(place: El, blur: f32, look: &Look) -> El {
    place
        .box_shadow(below(0.0, blur, halo(look)))
        .box_shadow(edge(look.acc))
}

/// A place that is still open.
pub fn open(place: El, look: &Look) -> El {
    place.box_shadow(edge(look.mut_))
}

/// A few things to do, one piece each. `at` is the one that is worked on.
pub fn pieces(done: &[bool], at: Option<usize>, look: &Look) -> El {
    let past = blend(look.bg, look.ink, 0.58);
    let all = row().w_full().gap(4.0);
    done.iter().enumerate().fold(all, |all, (place, done_)| {
        let piece = el().grow(1.0).h(10.0).radius(5.0);
        let share = (place + 1) as f32 / done.len() as f32;
        all.child(if *done_ {
            piece.fill(blend(past, look.ink, share))
        } else if at == Some(place) {
            at_work(piece.fill(low(look)), 12.0, look)
        } else {
            piece.fill(look.off)
        })
    })
}

/// Every file: what was added stands on the line, what was removed hangs from it.
pub fn mirror(files: &[Changed], look: &Look) -> El {
    const HIGH: f32 = 32.0;
    let most = |of: fn(&Changed) -> u32| files.iter().map(of).max().unwrap_or(0) as f32;
    let up = most(|file| file.added).max(1.0);
    let all = up + most(|file| file.removed);
    let line = up / all * HIGH;
    // The list has the last file first. Here time goes from left to right.
    let bars: Vec<(f32, f32)> = files
        .iter()
        .rev()
        .map(|file| (file.added as f32 / all * HIGH, file.removed as f32 / all * HIGH))
        .collect();
    let (off, add, del) = (look.off, look.add, look.del);
    let (add_low, del_low) = (blend(look.bg, add, 0.4), blend(look.bg, del, 0.5));
    canvas_with(move |[wide, _], _| {
        const GAP: f32 = 4.0;
        const WIDEST: f32 = 32.0;
        let count = bars.len().max(1) as f32;
        let bar = ((wide - GAP * (count - 1.0)) / count).min(WIDEST);
        let mut shape = Shape::new().rect([0.0, line, wide, 1.0], off);
        for (at, (added, removed)) in bars.iter().enumerate() {
            let x = at as f32 * (bar + GAP);
            let high = added.max(2.0);
            let above = [x, line - 1.0 - high, bar, high];
            shape = filled(shape, above, [3.0, 3.0, 1.0, 1.0], add, add_low);
            if *removed > 0.0 {
                let below = [x, line + 2.0, bar, removed.max(2.0)];
                shape = filled(shape, below, [1.0, 1.0, 3.0, 3.0], del_low, del);
            }
        }
        shape
    })
    .w_full()
    .h(HIGH)
}

/// A column for each day, `high` points for the largest one. The last one is today.
pub fn columns(days: &[u64], high: f32, look: &Look) -> El {
    let most = days.iter().copied().max().unwrap_or(0).max(1) as f32;
    let (past, dim) = (blend(look.bg, look.ink, 0.58), blend(look.bg, look.ink, 0.16));
    let column = |(place, day): (usize, &u64)| {
        let bar = el()
            .grow(1.0)
            .h((*day as f32 / most * high).max(2.0))
            .corners([4.0, 4.0, 1.0, 1.0]);
        if place + 1 == days.len() {
            bar.gradient(look.acc, low(look))
                .box_shadow(below(0.0, 12.0, halo(look)))
        } else {
            bar.gradient(past, dim)
        }
    };
    row()
        .w_full()
        .h(high)
        .gap(2.0)
        .items_end()
        .children(days.iter().enumerate().map(column))
}

/// A bar with round corners that goes from one colour at its top to another at its foot.
fn filled(shape: Shape, bar: [f32; 4], corners: [f32; 4], top: Color, foot: Color) -> Shape {
    let [x, y, _, h] = bar;
    let light = ShapeGradient::linear([x, y], [x, y + h], [(0.0, top), (1.0, foot)]);
    shape.fill_gradient(outline(bar, corners), light)
}

/// The outline of a rectangle with round corners, from the top left one on.
fn outline([x, y, w, h]: [f32; 4], corners: [f32; 4]) -> Vec<[f32; 2]> {
    const STEPS: usize = 8;
    let [a, b, c, d] = corners.map(|corner| corner.min(w / 2.0).min(h / 2.0));
    let quarter = |middle: [f32; 2], radius: f32, from: f32| {
        (0..=STEPS).map(move |step| {
            let turn = (from + step as f32 / STEPS as f32) * PI / 2.0;
            [middle[0] + radius * turn.cos(), middle[1] + radius * turn.sin()]
        })
    };
    quarter([x + a, y + a], a, 2.0)
        .chain(quarter([x + w - b, y + b], b, 3.0))
        .chain(quarter([x + w - c, y + h - c], c, 0.0))
        .chain(quarter([x + d, y + h - d], d, 1.0))
        .collect()
}

/// How full something is, from nothing to one.
pub fn arc(share: f32, look: &Look) -> El {
    let share = share.clamp(0.0, 1.0);
    let end = PI + share * PI;
    let whole = Path::arc(MIDDLE, RADIUS, PI, 2.0 * PI);
    let part = Path::arc(MIDDLE, RADIUS, PI, end.max(PI + 0.001));
    let mut shape = Shape::new().stroke_path(&whole, LINE, LineCap::Round, look.off);
    // What a blur of the line would leave: each ring adds what its distance has more than the next one.
    let light = |far: f32| {
        let side = |edge: f32| 1.0 / (1.0 + (-1.7 * edge / BLUR).exp());
        side(far + LINE / 2.0) - side(far - LINE / 2.0)
    };
    for far in (0..16).rev() {
        let far = far as f32;
        let more = light(far) - light(far + 1.0);
        shape = shape.stroke_path(&part, 2.0 * far + 1.0, LineCap::Round, look.acc.alpha(0.34 * more));
    }
    let tip = MIDDLE[0] + RADIUS * end.cos();
    let from = MIDDLE[0] - RADIUS;
    let light = ShapeGradient::linear(
        [from, 0.0],
        [tip.max(from + 0.01), 0.0],
        [(0.0, low(look)), (1.0, look.acc)],
    );
    canvas(shape.fill_gradient(band(end), light)).size(ARC[0], ARC[1])
}

/// The outline of the arc as far as `end`, with round ends.
fn band(end: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 48;
    let half = LINE / 2.0;
    let at =
        |middle: [f32; 2], radius: f32, turn: f32| [middle[0] + radius * turn.cos(), middle[1] + radius * turn.sin()];
    let along = move |radius: f32, from: f32, to: f32| {
        (0..=STEPS).map(move |step| at(MIDDLE, radius, from + (to - from) * step as f32 / STEPS as f32))
    };
    let cap = move |turn: f32, from: f32| {
        let middle = at(MIDDLE, RADIUS, turn);
        (1..12).map(move |step| at(middle, half, from + PI * step as f32 / 12.0))
    };
    along(RADIUS + half, PI, end)
        .chain(cap(end, end))
        .chain(along(RADIUS - half, end, PI))
        .chain(cap(PI, 2.0 * PI))
        .collect()
}

/// The light on a card of this size that a plan stands on.
pub fn washed(card: El, [wide, high]: [f32; 2], look: &Look) -> El {
    let light = [(0.0, look.acc.alpha(0.13)), (1.0, look.acc.alpha(0.0))];
    card.radial_gradient([0.92, 1.12], [wide * 0.75, high * 0.9], light)
}

/// The light on a card of this size whose subject is running.
pub fn lit(card: El, [wide, high]: [f32; 2], look: &Look) -> El {
    let light = [(0.0, look.acc.alpha(0.15)), (1.0, look.acc.alpha(0.0))];
    card.radial_gradient([0.88, 1.08], [wide * 0.75, high * 0.65], light)
}
