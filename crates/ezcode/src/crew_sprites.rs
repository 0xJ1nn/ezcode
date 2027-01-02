//! Exported 3D crew sprite sheets recorded from the desktop design, rendered via `El::pixels` + `live_offset`.

use std::sync::OnceLock;

use rune::{El, Live, Pixels, el};

/// Which exported 3D sprite sheet to display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteKind {
    /// Iris (violet ghost with headphones and scarf).
    Iris = 0,
    /// Otto (blue cube with glasses, bow tie, and lens).
    Otto = 1,
    /// Moss (cyan drop with helmet and vest).
    Moss = 2,
    /// Quill (pink bean with beret).
    Quill = 3,
    /// Pim (amber layered ball with beanie).
    Pim = 4,
    /// Translucent neutral placeholder figure for new/empty states.
    Nobody = 5,
}

impl SpriteKind {
    /// All six embedded sprites in index order.
    pub const ALL: [Self; 6] = [Self::Iris, Self::Otto, Self::Moss, Self::Quill, Self::Pim, Self::Nobody];

    /// The five selectable preset looks for new crew members.
    pub const PRESETS: [Self; 5] = [Self::Iris, Self::Otto, Self::Moss, Self::Quill, Self::Pim];

    /// Short preset slug used in `member.md` (`jelly/<slug>`).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Iris => "iris",
            Self::Otto => "otto",
            Self::Moss => "moss",
            Self::Quill => "quill",
            Self::Pim => "pim",
            Self::Nobody => "nobody",
        }
    }

    /// Human label for look selection.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Iris => "Violet",
            Self::Otto => "Blue",
            Self::Moss => "Cyan",
            Self::Quill => "Pink",
            Self::Pim => "Amber",
            Self::Nobody => "Blank",
        }
    }

    /// Resolves a member's look reference or slug to one of the exported 3D sprite sheets.
    #[must_use]
    pub fn for_member(slug: &str, look: Option<&str>) -> Self {
        let hint = look.unwrap_or(slug).to_ascii_lowercase();
        if hint.contains("iris") || hint.contains("ghost") || hint.contains("violet") {
            Self::Iris
        } else if hint.contains("otto") || hint.contains("cube") || hint.contains("blue") {
            Self::Otto
        } else if hint.contains("moss") || hint.contains("drop") || hint.contains("cyan") {
            Self::Moss
        } else if hint.contains("quill") || hint.contains("bean") || hint.contains("pink") {
            Self::Quill
        } else if hint.contains("pim") || hint.contains("ball") || hint.contains("amber") {
            Self::Pim
        } else {
            let sum = slug.bytes().fold(0usize, |acc, b| acc.wrapping_add(usize::from(b)));
            Self::PRESETS[sum % Self::PRESETS.len()]
        }
    }
}

/// Logical display size presets for exported 3D crew figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteSize {
    /// Card stand (`158 x 132` points, matching `stands(id, 132)`).
    Card = 0,
    /// Large member / meeting stand (`178 x 148` points, matching `stands(id, 148)`).
    Hero = 1,
    /// Inline approval quest avatar (`40 x 40` points).
    Quest = 2,
    /// Contextual sidebar row avatar (`32 x 32` points).
    Row = 3,
    /// Overlapping tag / island mini avatar (`22 x 22` points).
    Tiny = 4,
}

impl SpriteSize {
    const ALL: [Self; 5] = [Self::Card, Self::Hero, Self::Quest, Self::Row, Self::Tiny];

    #[must_use]
    const fn box_dims(self) -> (f32, f32) {
        match self {
            Self::Card => (158.0, 132.0),
            Self::Hero => (178.0, 148.0),
            Self::Quest => (40.0, 40.0),
            Self::Row => (32.0, 32.0),
            Self::Tiny => (22.0, 22.0),
        }
    }

    #[must_use]
    const fn is_square(self) -> bool {
        matches!(self, Self::Quest | Self::Row | Self::Tiny)
    }
}

/// Frame layout metadata for each recorded sprite sheet PNG.
#[derive(Debug, Clone, Copy)]
struct SheetMeta {
    frames: usize,
    cols: usize,
    rows: usize,
    cell: [f32; 2],
    at: [f32; 2],
    full: [f32; 2],
}

const METAS: [SheetMeta; 6] = [
    // iris.json
    SheetMeta {
        frames: 43,
        cols: 40,
        rows: 2,
        cell: [204.0, 220.0],
        at: [78.0, 13.0],
        full: [316.0, 264.0],
    },
    // otto.json
    SheetMeta {
        frames: 36,
        cols: 36,
        rows: 1,
        cell: [188.0, 162.0],
        at: [81.0, 59.0],
        full: [316.0, 264.0],
    },
    // moss.json
    SheetMeta {
        frames: 36,
        cols: 36,
        rows: 1,
        cell: [158.0, 184.0],
        at: [88.0, 45.0],
        full: [316.0, 264.0],
    },
    // quill.json
    SheetMeta {
        frames: 36,
        cols: 36,
        rows: 1,
        cell: [171.0, 159.0],
        at: [79.0, 73.0],
        full: [316.0, 264.0],
    },
    // pim.json
    SheetMeta {
        frames: 36,
        cols: 36,
        rows: 1,
        cell: [193.0, 171.0],
        at: [71.0, 56.0],
        full: [316.0, 264.0],
    },
    // nobody.json
    SheetMeta {
        frames: 43,
        cols: 43,
        rows: 1,
        cell: [188.0, 206.0],
        at: [76.0, 28.0],
        full: [316.0, 264.0],
    },
];

static DECODED: [OnceLock<Pixels>; 6] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

fn png_bytes(kind: SpriteKind) -> &'static [u8] {
    match kind {
        SpriteKind::Iris => include_bytes!("../assets/crew/iris.png"),
        SpriteKind::Otto => include_bytes!("../assets/crew/otto.png"),
        SpriteKind::Moss => include_bytes!("../assets/crew/moss.png"),
        SpriteKind::Quill => include_bytes!("../assets/crew/quill.png"),
        SpriteKind::Pim => include_bytes!("../assets/crew/pim.png"),
        SpriteKind::Nobody => include_bytes!("../assets/crew/nobody.png"),
    }
}

fn sheet_pixels(kind: SpriteKind) -> &'static Pixels {
    DECODED[kind as usize].get_or_init(|| match rune::image::png_rgba8(png_bytes(kind)) {
        Ok(img) => {
            let (w, h) = img.dimensions();
            Pixels::from_rgba(w, h, img.into_raw())
        }
        Err(_) => Pixels::new(),
    })
}

/// Computes `(ox, oy, cw, ch, sheet_w, sheet_h)` in logical points for `meta` inside `size`.
fn geometry(meta: SheetMeta, size: SpriteSize) -> (f32, f32, f32, f32, f32, f32) {
    let (bw, bh) = size.box_dims();
    if size.is_square() {
        let scale = (bw / meta.cell[0]).min(bh / meta.cell[1]);
        let cw = meta.cell[0] * scale;
        let ch = meta.cell[1] * scale;
        let ox = (bw - cw) * 0.5;
        let oy = (bh - ch) * 0.5;
        let sw = cw * (meta.cols as f32);
        let sh = ch * (meta.rows as f32);
        (ox, oy, cw, ch, sw, sh)
    } else {
        let sx = bw / meta.full[0];
        let sy = bh / meta.full[1];
        let cw = meta.cell[0] * sx;
        let ch = meta.cell[1] * sy;
        let ox = meta.at[0] * sx;
        let oy = meta.at[1] * sy;
        let sw = cw * (meta.cols as f32);
        let sh = ch * (meta.rows as f32);
        (ox, oy, cw, ch, sw, sh)
    }
}

/// Live animation offsets for every exported crew sprite and size preset (updated without re-layout).
pub struct SpriteClock {
    offsets: [[Live<[f32; 2]>; 5]; 6],
    step: usize,
    last_time: f64,
}

impl std::fmt::Debug for SpriteClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpriteClock").field("step", &self.step).finish()
    }
}

impl Default for SpriteClock {
    fn default() -> Self {
        let offsets = std::array::from_fn(|_| std::array::from_fn(|_| Live::new([0.0, 0.0])));
        Self {
            offsets,
            step: 0,
            last_time: 0.0,
        }
    }
}

impl SpriteClock {
    /// Seconds between exported sprite frames (recorded at 12 fps).
    pub const FRAME_SECS: f64 = 1.0 / 12.0;

    /// Advances sprite frame offsets at 12 fps without triggering layout; pauses when `still` is true.
    pub fn tick(&mut self, now: f64, still: bool) -> bool {
        if still {
            if self.step != 0 {
                self.step = 0;
                self.apply_offsets();
            }
            return false;
        }
        if now - self.last_time < Self::FRAME_SECS {
            return false;
        }
        self.last_time = now;
        self.step = self.step.wrapping_add(1);
        self.apply_offsets();
        true
    }

    fn apply_offsets(&self) {
        for kind in SpriteKind::ALL {
            let meta = METAS[kind as usize];
            let frame = self.step % meta.frames;
            let col = (frame % meta.cols) as f32;
            let row = (frame / meta.cols) as f32;
            for size in SpriteSize::ALL {
                let (_, _, cw, ch, _, _) = geometry(meta, size);
                self.offsets[kind as usize][size as usize].set([-col * cw, -row * ch]);
            }
        }
    }

    /// Time of the next sprite frame.
    #[must_use]
    pub fn next_wake(&self) -> f64 {
        self.last_time + Self::FRAME_SECS
    }
}

/// Renders an exported 3D crew sprite sheet inside a clipped window driven by `live_offset`.
#[must_use]
pub fn figure(clock: &SpriteClock, kind: SpriteKind, size: SpriteSize, name: &str) -> El {
    let meta = METAS[kind as usize];
    let (bw, bh) = size.box_dims();
    let (ox, oy, cw, ch, sw, sh) = geometry(meta, size);
    let pixels = sheet_pixels(kind);
    let live = &clock.offsets[kind as usize][size as usize];
    let sheet = el().size(sw, sh).pixels(pixels).live_offset(live);
    let viewport = el().absolute(ox, oy).size(cw, ch).clip_rounded(0.0).child(sheet);
    el().role("img").label(name.to_owned()).size(bw, bh).child(viewport)
}
