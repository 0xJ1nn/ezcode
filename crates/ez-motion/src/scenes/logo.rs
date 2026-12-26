//! The logo, solid, from the outlines of its letters.

use std::sync::LazyLock;

use super::shape::{Near, P3, Part, len2, outline, slab};

/// A letter of the logo: where it stands, its size, its colour and its outline.
struct Glyph {
    x: f64,
    y: f64,
    scale: f64,
    part: Part,
    path: &'static str,
}

const ICON: [Glyph; 3] = [
    Glyph {
        x: 219.69,
        y: 619.5,
        scale: 0.35833,
        part: Part::Accent,
        path: "M31 43 211 300 31 557H190L370 300L190 43Z",
    },
    Glyph {
        x: 357.38,
        y: 619.5,
        scale: 0.35833,
        part: Part::Ink,
        path: "M353 -12Q256 -12 185.0 26.5Q114 65 75.5 135.5Q37 206 37 302Q37 398 75.0 467.5Q113 537 183.0 574.5Q253 612 347 612Q439 612 505.0 576.5Q571 541 607.0 474.5Q643 408 643 317V265H181Q189 189 233.5 148.5Q278 108 352 108Q407 108 441.5 128.5Q476 149 490 190H640Q619 95 543.5 41.5Q468 -12 353 -12ZM184 366H500Q491 428 452.0 460.5Q413 493 347 493Q282 493 240.0 460.0Q198 427 184 366Z",
    },
    Glyph {
        x: 595.05,
        y: 619.5,
        scale: 0.35833,
        part: Part::Ink,
        path: "M33 0V92L361 481H51V600H547V508L219 119H553V0Z",
    },
];
const WORD: [Glyph; 6] = [
    Glyph {
        x: 0.7,
        y: 90.98,
        scale: 0.1,
        part: Part::Ink,
        path: "M348 -12Q256 -12 187.0 26.5Q118 65 79.5 135.0Q41 205 41 300Q41 395 79.0 465.0Q117 535 186.0 573.5Q255 612 348 612Q462 612 537.0 555.0Q612 498 634 395H497Q482 444 444.5 469.0Q407 494 348 494Q269 494 223.0 443.0Q177 392 177 300Q177 208 223.0 157.0Q269 106 348 106Q472 106 500 215H637Q617 106 542.0 47.0Q467 -12 348 -12Z",
    },
    Glyph {
        x: 62.1,
        y: 90.98,
        scale: 0.1,
        part: Part::Ink,
        path: "M355 -12Q260 -12 189.5 26.5Q119 65 80.0 135.0Q41 205 41 300Q41 395 79.5 465.0Q118 535 189.0 573.5Q260 612 356 612Q453 612 523.0 574.0Q593 536 631.0 466.0Q669 396 669 300Q669 205 631.0 134.5Q593 64 522.5 26.0Q452 -12 355 -12ZM355 106Q440 106 486.5 158.0Q533 210 533 300Q533 392 486.5 443.0Q440 494 355 494Q271 494 224.0 442.5Q177 391 177 300Q177 210 224.0 158.0Q271 106 355 106Z",
    },
    Glyph {
        x: 129.5,
        y: 90.98,
        scale: 0.1,
        part: Part::Ink,
        path: "M326 -12Q235 -12 171.0 26.5Q107 65 74.0 135.0Q41 205 41 300Q41 395 73.5 465.5Q106 536 167.5 574.0Q229 612 314 612Q384 612 434.0 585.5Q484 559 511 510H515V840H651V137H719V0H578V95H536Q505 43 452.5 15.5Q400 -12 326 -12ZM349 105Q425 105 470.0 148.0Q515 191 515 264V336Q515 409 470.0 452.0Q425 495 349 495Q266 495 221.5 443.0Q177 391 177 300Q177 209 221.5 157.0Q266 105 349 105Z",
    },
    Glyph {
        x: 201.8,
        y: 90.98,
        scale: 0.1,
        part: Part::Ink,
        path: "M353 -12Q258 -12 187.5 26.5Q117 65 79.0 136.0Q41 207 41 302Q41 397 78.5 466.5Q116 536 185.0 574.0Q254 612 348 612Q438 612 503.0 576.5Q568 541 603.5 475.5Q639 410 639 320V270H171Q179 188 226.0 143.5Q273 99 352 99Q410 99 447.0 121.0Q484 143 498 187H636Q614 93 539.5 40.5Q465 -12 353 -12ZM175 365H509Q501 431 459.0 466.5Q417 502 348 502Q279 502 234.0 466.5Q189 431 175 365Z",
    },
    Glyph {
        x: 272.55,
        y: 30.5,
        scale: 0.042,
        part: Part::Accent,
        path: "M353 -12Q256 -12 185.0 26.5Q114 65 75.5 135.5Q37 206 37 302Q37 398 75.0 467.5Q113 537 183.0 574.5Q253 612 347 612Q439 612 505.0 576.5Q571 541 607.0 474.5Q643 408 643 317V265H181Q189 189 233.5 148.5Q278 108 352 108Q407 108 441.5 128.5Q476 149 490 190H640Q619 95 543.5 41.5Q468 -12 353 -12ZM184 366H500Q491 428 452.0 460.5Q413 493 347 493Q282 493 240.0 460.0Q198 427 184 366Z",
    },
    Glyph {
        x: 301.11,
        y: 30.5,
        scale: 0.042,
        part: Part::Accent,
        path: "M33 0V92L361 481H51V600H547V508L219 119H553V0Z",
    },
];

type Loop = Vec<[f64; 2]>;

/// The letters of one colour as distances on a grid, worked out once and then only looked up.
pub(super) struct Field {
    left: f64,
    right: f64,
    bottom: f64,
    top: f64,
    columns: usize,
    rows: usize,
    grid: Vec<f32>,
}

/// The two colours of a drawing of the logo.
pub(super) struct Logo {
    pub(super) ink: Field,
    pub(super) accent: Field,
}

pub(super) static ICON_FIELD: LazyLock<Logo> = LazyLock::new(|| Logo::new(&ICON, 2.7));
static WORD_FIELD: LazyLock<Logo> = LazyLock::new(|| Logo::new(&WORD, 3.1));

pub(super) fn icon(near: &mut Near, [x, y, z]: P3, _: f64) {
    near.ink(slab(ICON_FIELD.ink.at(x, y), z, 0.2) * 0.9);
    near.accent(slab(ICON_FIELD.accent.at(x, y), z, 0.2) * 0.9);
}

pub(super) fn wordmark(near: &mut Near, [x, y, z]: P3, _: f64) {
    near.ink(slab(WORD_FIELD.ink.at(x, y), z, 0.13) * 0.9);
    near.accent(slab(WORD_FIELD.accent.at(x, y), z, 0.13) * 0.9);
}

impl Logo {
    fn new(glyphs: &[Glyph], wide: f64) -> Self {
        let mut loops: Vec<(Part, Loop)> = glyphs
            .iter()
            .flat_map(|glyph| trace(glyph).into_iter().map(|line| (glyph.part, line)))
            .collect();
        let around = Bounds::of(loops.iter().flat_map(|(_, line)| line));
        let scale = wide / (around.right - around.left);
        let (x, y) = ((around.left + around.right) / 2.0, (around.bottom + around.top) / 2.0);
        for point in loops.iter_mut().flat_map(|(_, line)| line) {
            *point = [(point[0] - x) * scale, (point[1] - y) * scale];
        }
        let of = |part: Part| -> Vec<Loop> {
            let own = loops.iter().filter(|(of, _)| *of == part);
            own.map(|(_, line)| line.clone()).collect()
        };
        Self {
            ink: Field::new(&of(Part::Ink)),
            accent: Field::new(&of(Part::Accent)),
        }
    }
}

/// The closed lines of a letter; its curves become short straight ones.
fn trace(glyph: &Glyph) -> Vec<Loop> {
    let (mut loops, mut line) = (Vec::new(), Loop::new());
    let (mut x, mut y) = (0.0, 0.0);
    for part in glyph
        .path
        .split_inclusive(|c: char| c.is_ascii_uppercase())
        .zip(glyph.path.split(|c: char| c.is_ascii_uppercase()).skip(1))
    {
        let numbers: Vec<f64> = part.1.split(' ').filter_map(|n| n.parse().ok()).collect();
        match (part.0.chars().last(), numbers.as_slice()) {
            (Some('H'), [to]) => line.push([*to, y]),
            (Some('V'), [to]) => line.push([x, *to]),
            (Some('Q'), curves) => {
                for curve in curves.as_chunks::<4>().0 {
                    let from = line.last().copied().unwrap_or([x, y]);
                    line.extend((1..=5).map(|step| bend(from, curve, f64::from(step) / 5.0)));
                }
            }
            (Some('Z'), _) => loops.push(std::mem::take(&mut line)),
            (_, points) => line.extend(points.as_chunks::<2>().0),
        }
        [x, y] = line.last().copied().unwrap_or([x, y]);
    }
    for line in &mut loops {
        for point in line.iter_mut() {
            *point = [glyph.x + point[0] * glyph.scale, -(glyph.y - point[1] * glyph.scale)];
        }
        // A point written twice would be an edge with no length.
        let next: Loop = line.iter().cycle().skip(1).take(line.len()).copied().collect();
        let mut after = next.iter();
        line.retain(|at| {
            after
                .next()
                .is_some_and(|to| (at[0] - to[0]).abs() + (at[1] - to[1]).abs() > 1e-6)
        });
    }
    loops
}

/// The point `t` of the way along a curve.
fn bend(from: [f64; 2], curve: &[f64; 4], t: f64) -> [f64; 2] {
    let q = 1.0 - t;
    let along = |side: usize| q * q * from[side] + 2.0 * q * t * curve[side] + t * t * curve[side + 2];
    [along(0), along(1)]
}

#[derive(Clone, Copy)]
struct Bounds {
    left: f64,
    right: f64,
    bottom: f64,
    top: f64,
}

impl Bounds {
    fn of<'a>(points: impl Iterator<Item = &'a [f64; 2]>) -> Self {
        let none = Self {
            left: f64::MAX,
            right: f64::MIN,
            bottom: f64::MAX,
            top: f64::MIN,
        };
        points.fold(none, |all, [x, y]| Self {
            left: all.left.min(*x),
            right: all.right.max(*x),
            bottom: all.bottom.min(*y),
            top: all.top.max(*y),
        })
    }

    fn far(self, x: f64, y: f64) -> f64 {
        let across = (self.left - x).max(x - self.right).max(0.0);
        len2(across, (self.bottom - y).max(y - self.top).max(0.0))
    }
}

impl Field {
    const PAD: f64 = 0.06;
    const CELL: f64 = 0.014;

    fn new(loops: &[Loop]) -> Self {
        let around = Bounds::of(loops.iter().flatten());
        let (left, right) = (around.left - Self::PAD, around.right + Self::PAD);
        let (bottom, top) = (around.bottom - Self::PAD, around.top + Self::PAD);
        let count = |from: f64, to: f64| ((to - from) / Self::CELL).ceil() as usize + 1;
        let (columns, rows) = (count(left, right), count(bottom, top));
        let bounded: Vec<(Bounds, &Loop)> = loops.iter().map(|line| (Bounds::of(line.iter()), line)).collect();
        let mut grid = Vec::with_capacity(columns * rows);
        for j in 0..rows {
            for i in 0..columns {
                let (x, y) = (left + i as f64 * Self::CELL, bottom + j as f64 * Self::CELL);
                let (mut near, mut side) = (9.0_f64, 1.0);
                for (bounds, line) in &bounded {
                    // A line this far off is neither the nearest nor around the point.
                    if bounds.far(x, y) >= near {
                        continue;
                    }
                    let far = outline(x, y, line);
                    near = near.min(far.abs());
                    if far < 0.0 {
                        side = -side;
                    }
                }
                grid.push((near * side) as f32);
            }
        }
        Self {
            left,
            right,
            bottom,
            top,
            columns,
            rows,
            grid,
        }
    }

    /// How far a point is from the letters; below zero, it lies in one.
    pub(super) fn at(&self, x: f64, y: f64) -> f64 {
        let bounds = Bounds {
            left: self.left,
            right: self.right,
            bottom: self.bottom,
            top: self.top,
        };
        let out = bounds.far(x, y);
        if out > 0.0 {
            return out + Self::PAD * 0.8;
        }
        let u = ((x - self.left) / Self::CELL).clamp(0.0, self.columns as f64 - 1.001);
        let v = ((y - self.bottom) / Self::CELL).clamp(0.0, self.rows as f64 - 1.001);
        let (f, h) = (u - u.floor(), v - v.floor());
        let from = v as usize * self.columns + u as usize;
        let row = |from: usize| f64::from(self.grid[from]) * (1.0 - f) + f64::from(self.grid[from + 1]) * f;
        row(from) * (1.0 - h) + row(from + self.columns) * h
    }
}
