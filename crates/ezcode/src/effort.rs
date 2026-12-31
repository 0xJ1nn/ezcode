//! How hard the model thinks: a picture of it, its name, and a slider with the levels the model has.

use std::sync::LazyLock;

use ez_protocol::Effort;
use rune::{Curve, El, ElementShader, FocusGroupAxis, Live, ShaderSpec, Tx, col, el, row, text};

use crate::conversation::SPRING;
use crate::look::{BODY, Look, SMALL, below, head};
use crate::shine::Shine;
use crate::window::Window;
use crate::words;

impl Window {
    /// How much light the effort gives, from nothing to one.
    pub(crate) fn lift(&self) -> f32 {
        let count = self.choices.levels.len();
        if count < 2 {
            0.4
        } else if self.choices.at_the_top() {
            1.0
        } else {
            0.12 + 0.6 * self.choices.place() as f32 / (count - 1) as f32
        }
    }

    /// Chooses how much the model thinks, and lights the window at the highest level.
    pub(crate) fn set_effort(&mut self, level: Effort, tx: &mut Tx) {
        if self.choices.level() == Some(level) {
            return;
        }
        self.choices.effort = level;
        self.tell_effort(level);
        if self.choices.at_the_top() && !self.still.get() {
            self.glow.ring(self.choices.place(), self.choices.levels.len());
            self.ring_out(tx);
        }
    }
}

/// The width of the picture and of the slider under it.
const WIDE: f32 = 324.0;
const HIGH: f32 = 66.0;
/// The space between the slider and the levels in it.
const PAD: f32 = 2.0;
/// How long a picture stays, in seconds.
const PICTURE: f64 = 0.012;

static SPEC: LazyLock<ShaderSpec> =
    LazyLock::new(|| ShaderSpec::new(concat!(include_str!("light.wgsl"), "\n", include_str!("effort.wgsl"))));

/// What moves in the picture.
#[derive(Debug)]
pub struct Glow {
    clock: Live<f32>,
    energy: Live<f32>,
    since: Live<f32>,
    from: f32,
    seen: f64,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            clock: Live::new(1.0),
            energy: Live::new(0.4),
            since: Live::new(9.0),
            from: 0.0,
            seen: 0.0,
        }
    }
}

impl Glow {
    /// Sends a ring out from the level at `place` of `count`.
    pub fn ring(&mut self, place: usize, count: usize) {
        self.from = WIDE * (place as f32 + 0.5) / count.max(1) as f32;
        self.since.set(0.0);
    }

    /// Moves the picture on towards `wanted`, and asks for the next step.
    pub fn step(&mut self, now: f64, wanted: f32, tx: &mut Tx) {
        if now - self.seen >= PICTURE {
            let passed = (now - self.seen).min(0.1) as f32;
            self.seen = now;
            let energy = self.energy.get();
            let energy = energy + (wanted - energy) * (1.0 - (-passed * 7.0).exp());
            self.energy.set(energy);
            self.clock.set(self.clock.get() + passed * (0.35 + 1.1 * energy));
            self.since.set((self.since.get() + passed).min(9.0));
            tx.live_only();
        }
        tx.wake_at(self.seen + PICTURE);
    }

    /// Shows `wanted` at once, for a window in which nothing moves.
    pub fn rest(&mut self, wanted: f32) {
        self.energy.set(wanted);
    }

    fn shader(&self, look: &Look) -> ElementShader {
        let shader = ElementShader::new(&*SPEC)
            .uniform_vec4([self.from, HIGH / 2.0, 0.0, 0.0])
            .live_f32(&self.clock)
            .live_f32(&self.energy)
            .live_f32(&self.since)
            .uniform_f32(1.0);
        look.glow.into_iter().fold(shader, |shader, color| {
            let part = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.0;
            shader.uniform_vec4([part(16), part(8), part(0), 1.0])
        })
    }
}

/// What opens above the effort in the prompt box.
pub fn panel(window: &Window, look: &Look) -> El {
    let choices = &window.choices;
    let (name, about) = choices.level().map_or(("", ""), words::effort);
    let top = choices.at_the_top();
    let style = head(20.0, 500.0, 28.0, 0.0);
    let name = match window.moment().filter(|_| top) {
        Some(now) => Shine::top(look).over(name, style, now),
        None => text(name).font(style).color(look.ink),
    };
    let picture = el()
        .w(WIDE)
        .h(HIGH)
        .radius(look.corner(8.0))
        .clip_rounded(look.corner(8.0))
        .fill(look.up)
        .shader(window.glow.shader(look));
    let said = row()
        .items_baseline()
        .gap(8.0)
        .padding(8.0)
        .child(name)
        .child(text(about).font(BODY).color(look.mut_));
    col()
        .role("dialog")
        .label("Effort")
        .w(WIDE + 16.0)
        .padding(8.0)
        .child(picture)
        .child(said)
        .child(track(window, look))
}

fn track(window: &Window, look: &Look) -> El {
    let choices = &window.choices;
    let count = choices.levels.len();
    let each = (WIDE - 2.0 * PAD) / count.max(1) as f32;
    let place = choices.place();
    let top = choices.at_the_top();
    let thumb = el()
        .key("thumb")
        .absolute(PAD, PAD)
        .size(each, 28.0)
        .radius(look.corner(6.0))
        .fill(if top { look.acc } else { look.thumb })
        .box_shadow(below(1.0, 3.0, rune::Color::BLACK.alpha(0.24)))
        .offset(each * place as f32, 0.0)
        .offset_motion(Curve::tween(0.36, SPRING));
    let all = row()
        .key("levels")
        .role("radiogroup")
        .label("Effort")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .focus_follows()
        .w(WIDE)
        .padding(PAD)
        .radius(look.corner(8.0))
        .fill(look.fill)
        .child(thumb);
    choices.levels.iter().enumerate().fold(all, |all, (at, level)| {
        let chosen = at == place;
        let ink = match (chosen, top) {
            (true, true) => look.on_acc,
            (true, false) => look.ink,
            (false, _) => look.mut_,
        };
        let name = words::effort(*level).0;
        let level = *level;
        let one = row()
            .key(format!("level-{name}"))
            .role("radio")
            .label(name)
            .checked(chosen)
            .focusable(true)
            .w(each)
            .h(28.0)
            .center()
            .radius(look.corner(6.0))
            .child(text(name).font(SMALL).color(ink))
            .on_press(move |window: &mut Window, tx: &mut Tx| window.set_effort(level, tx));
        all.child(if chosen { one.autofocus() } else { one })
    })
}
