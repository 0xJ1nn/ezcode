//! The light behind the conversation. It moves by itself and never makes the window draw anything else again.

use std::sync::LazyLock;

use rune::{ElementShader, Live, ShaderSpec, Tx};

use crate::look::Look;

/// What the light is seen through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Texture {
    /// Round dots.
    Dots,
    /// An ordered pattern of small squares.
    Dither,
    /// Film grain.
    Grain,
    /// Smoke.
    Smoke,
    /// Ribbed glass.
    Glass,
    /// Large squares.
    Pixels,
    /// Wavy lines.
    Lines,
}

/// How a texture is drawn: its number in the shader, the width of an edge, and the squares it is made of.
struct Grain {
    number: u8,
    edge: f32,
    square: f32,
}

/// Every texture, one of which is taken each time the app opens.
pub const TEXTURES: [Texture; 7] = [
    Texture::Dots,
    Texture::Dither,
    Texture::Grain,
    Texture::Smoke,
    Texture::Glass,
    Texture::Pixels,
    Texture::Lines,
];

static SPECS: LazyLock<[ShaderSpec; 7]> = LazyLock::new(|| {
    TEXTURES.map(|texture| {
        let number = texture.grain().number;
        ShaderSpec::new(format!(
            "const TEXTURE: i32 = {number};\n{}\n{}",
            include_str!("light.wgsl"),
            include_str!("background.wgsl")
        ))
    })
});

impl Texture {
    fn grain(self) -> Grain {
        let (number, edge, square) = match self {
            Self::Dots => (1, 0.7 / 1.5, 0.0),
            Self::Dither => (2, 0.7, 1.0),
            Self::Grain => (3, 0.7, 1.0),
            Self::Smoke => (4, 0.7 / 0.4, 0.0),
            Self::Glass => (5, 0.7 / 0.75, 0.0),
            Self::Pixels => (6, 0.7, 1.0),
            Self::Lines => (7, 0.7 / 1.5, 0.0),
        };
        Grain { number, edge, square }
    }
}

/// Where the light keeps clear, as left, top, right and bottom inside the sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clear {
    /// The text.
    pub text: [f32; 4],
    /// The prompt box.
    pub prompt: [f32; 4],
}

/// The light of one window.
#[derive(Debug)]
pub struct Background {
    texture: Option<Texture>,
    clock: Live<f32>,
    energy: Live<f32>,
    since_ring: Live<f32>,
    ring_at: [f32; 2],
    seen: f64,
}

impl Background {
    /// A light seen through `texture`, or none.
    #[must_use]
    pub fn new(texture: Option<Texture>) -> Self {
        Self {
            texture,
            clock: Live::new(2.0),
            energy: Live::new(0.3),
            since_ring: Live::new(9.0),
            ring_at: [0.0; 2],
            seen: 0.0,
        }
    }

    /// Sends a ring of light out from a point of the sheet: a message was sent.
    pub fn ring(&mut self, from: [f32; 2]) {
        self.ring_at = from;
        self.since_ring.set(0.0);
    }

    /// Moves the light on to `now`, towards the energy the session has, and asks for the next step: thirty a second
    /// while something works, twelve at rest.
    pub fn step(&mut self, now: f64, wanted: f32, tx: &mut Tx) {
        if self.texture.is_none() {
            return;
        }
        let lively = wanted > 0.0 || self.since_ring.get() < 1.6;
        let every = if lively { 0.030 } else { 0.080 };
        if now - self.seen >= every {
            let passed = (now - self.seen).min(0.1) as f32;
            self.seen = now;
            let energy = self.energy.get();
            let energy = energy + (wanted - energy) * (1.0 - (-passed * 3.0).exp());
            self.energy.set(energy);
            self.clock.set(self.clock.get() + passed * (0.1 + 0.75 * energy));
            self.since_ring.set((self.since_ring.get() + passed).min(9.0));
            tx.live_only();
        }
        tx.wake_at(self.seen + every);
    }

    /// The shader of the sheet, with what it keeps clear of and how much of the light there is.
    #[must_use]
    pub fn shader(&self, look: &Look, clear: Clear, strength: f32) -> Option<ElementShader> {
        let grain = self.texture?.grain();
        let spec = SPECS.get(usize::from(grain.number) - 1)?;
        let mut shader = ElementShader::new(spec)
            .uniform_vec4([self.ring_at[0], self.ring_at[1], 0.0, 0.0])
            .live_f32(&self.clock)
            .live_f32(&self.energy)
            .live_f32(&self.since_ring)
            .uniform_f32(strength)
            .uniform_vec4(clear.text)
            .uniform_vec4(clear.prompt)
            .uniform_vec4([20.0, grain.edge, grain.square, 0.0]);
        for color in look.light {
            let part = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
            shader = shader.uniform_vec4([part(16), part(8), part(0), 1.0]);
        }
        Some(shader)
    }
}
