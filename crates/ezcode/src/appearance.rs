//! The Appearance sheet: the theme, what is behind the conversation, and how everything is drawn.

use rune::{Color, Drag, El, Phase, ScrollSpec, Tx, col, el, row, text};

use crate::background::Texture;
use crate::icons;
use crate::look::{ICE, Look, MEDIUM, NUMBER, SMALL, Theme, below, blend, head, ring};
use crate::over::Over;
use crate::parts::{icon_button, quiet_button, raised_button};
use crate::style::{Accent, Behind, Scale, Spacing, Style, any_texture};
use crate::window::Window;

/// How wide the sheet is.
pub const WIDE: f32 = 640.0;
/// How many pictures stand side by side, and the room between them.
const ACROSS: usize = 5;
const BETWEEN: f32 = 12.0;
/// The size of a picture.
const PICTURE: (f32, f32) = ((WIDE - 48.0 - 4.0 * BETWEEN) / 5.0, 72.0);
/// How wide a slider is, and the round part of it that you hold.
const SLIDER: f32 = 200.0;
const HANDLE: f32 = 16.0;

/// The whole sheet.
pub fn sheet(window: &Window, look: &Look) -> El {
    let title = text("Appearance")
        .font(head(20.0, 500.0, 28.0, -0.2))
        .color(look.ink)
        .role("heading")
        .grow(1.0);
    let close = icon_button("close-sheet", &icons::CLOSE, "Close", look.mut_, look);
    let top = row()
        .w_full()
        .h(56.0)
        .pl(24.0)
        .pr(16.0)
        .center_y()
        .child(title)
        .child(close.on_press(|window: &mut Window| window.over = None));
    let reset = quiet_button("reset-look", "Reset", look)
        .on_press(|window: &mut Window, tx: &mut Tx| window.restyle(Style::default(), tx));
    let done = raised_button("done", "Done", look).on_press(|window: &mut Window| window.over = None);
    let foot = row()
        .w_full()
        .h(56.0)
        .px(24.0)
        .center_y()
        .child(reset)
        .child(el().grow(1.0))
        .child(done);
    let line = el().w_full().h(1.0).fill(look.hair);
    col()
        .w_full()
        .child(top)
        .child(
            col()
                .key("looks")
                .w_full()
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body(window, look)),
        )
        .child(el().w_full().child(foot).child(line.absolute(0.0, 0.0)))
}

fn body(window: &Window, look: &Look) -> El {
    let style = window.style;
    let themes = Theme::ALL.map(|theme| {
        let picture = small_window(theme, style.corners);
        choice(theme.name(), picture, style.theme == theme, theme.look().hair, look)
            .on_press(move |window: &mut Window, tx: &mut Tx| window.restyle(Style { theme, ..window.style }, tx))
    });
    let behind = Behind::all().map(|behind| {
        let picture = match behind {
            Behind::Random => light(window, Some(window.drawn), look),
            Behind::Nothing => light(window, None, look),
            Behind::Light(texture) => light(window, Some(texture), look),
        };
        choice(behind.name(), picture, style.behind == behind, look.hair, look)
            .on_press(move |window: &mut Window, tx: &mut Tx| window.put_behind(behind, tx))
    });
    let heading = text("Chat background").font(MEDIUM).color(look.ink).role("heading");
    let options = col()
        .w_full()
        .mt(16.0)
        .child(option("Accent", accents(style, look), look))
        .child(line(look))
        .child(option("Spacing", spacings(style, look), look))
        .child(line(look))
        .child(option("Corners", slider(style, Scale::Corners, look), look))
        .child(line(look))
        .child(option("Zoom", slider(style, Scale::Zoom, look), look));
    col()
        .w_full()
        .pt(8.0)
        .px(24.0)
        .pb(24.0)
        .child(rows("Theme", themes))
        .child(row().pt(24.0).pb(12.0).child(heading))
        .child(rows("Chat background", behind))
        .child(options)
}

/// Pictures to choose from, five side by side.
fn rows(name: &'static str, all: impl IntoIterator<Item = El>) -> El {
    let mut all = all.into_iter().peekable();
    let mut lines = col().w_full().gap(BETWEEN).role("radiogroup").label(name).focus_group();
    while all.peek().is_some() {
        let line = row().gap(BETWEEN);
        lines = lines.child(all.by_ref().take(ACROSS).fold(line, El::child));
    }
    lines
}

fn choice(name: &'static str, picture: El, chosen: bool, hair: Color, look: &Look) -> El {
    let around = if chosen {
        rune::Shadow {
            spread: 2.0,
            ..ring(look.mark())
        }
    } else {
        ring(hair)
    };
    let (wide, high) = PICTURE;
    let picture = el()
        .size(wide, high)
        .radius(look.corner(8.0))
        .box_shadow(around)
        .child(picture.size(wide, high).clip_rounded(look.corner(8.0)));
    col()
        .key(format!("choose-{name}"))
        .role("radio")
        .label(name)
        .checked(chosen)
        .focusable(true)
        .gap(8.0)
        .child(picture)
        .child(text(name).font(SMALL).color(look.ink))
}

/// A window in small, in the colours of `theme`.
fn small_window(theme: Theme, corners: u8) -> El {
    let look = theme.look().with(Accent::Blue, corners);
    let bar = |part: f32, ink: Color| el().h(4.0).w_frac(part).radius(2.0).fill(ink);
    let lines = |many: usize, ink: Color| {
        let all = col().h_full().py(8.0).px(6.0).gap(4.0).child(bar(1.0, ink.alpha(0.7)));
        (1..many).fold(all, |all, _| all.child(bar(0.76, look.mut_.alpha(0.5))))
    };
    let (dark, ink) = match theme {
        Theme::Duo => (Look::black_side().side, Color::WHITE),
        Theme::Black | Theme::Graphite | Theme::White | Theme::Silver => (look.side, look.ink),
    };
    let button = el().w_full().h(12.0).mt(12.0).radius(4.0).fill(look.acc);
    row()
        .fill(look.bg)
        .child(lines(3, ink).w_frac(0.28).fill(dark))
        .child(lines(2, look.ink).grow(1.0).child(button))
        .child(lines(3, look.ink).w_frac(0.26).fill(look.side))
}

fn light(window: &Window, texture: Option<Texture>, look: &Look) -> El {
    let sheet = el().fill(look.bg);
    match texture.and_then(|texture| window.background.picture(texture, look)) {
        Some(shader) => sheet.shader(shader),
        None => sheet,
    }
}

fn line(look: &Look) -> El {
    // The line lies on the row below it and takes no room.
    el().w_full()
        .h(0.0)
        .child(el().absolute(0.0, -1.0).w_full().h(1.0).fill(look.hair))
}

fn option(name: &'static str, control: El, look: &Look) -> El {
    let name = text(name).font(MEDIUM).color(look.ink).grow(1.0);
    row().w_full().h(48.0).gap(16.0).center_y().child(name).child(control)
}

fn accents(style: Style, look: &Look) -> El {
    let all = row().gap(8.0).role("radiogroup").label("Accent").focus_group();
    Accent::ALL.into_iter().fold(all, |all, accent| {
        let color = match accent {
            Accent::Blue => look.mark(),
            Accent::Ice => Color::srgb(ICE),
            Accent::Ink => look.ink,
        };
        let chosen = style.accent == accent;
        let one = row()
            .key(format!("accent-{}", accent.name()))
            .role("radio")
            .label(accent.name())
            .help(accent.name())
            .checked(chosen)
            .focusable(true)
            .size(24.0, 24.0)
            .radius(12.0)
            .fill(color)
            .border(1.0, look.hair)
            .on_press(move |window: &mut Window, tx: &mut Tx| window.restyle(Style { accent, ..window.style }, tx));
        if !chosen {
            return all.child(one);
        }
        // A ring with room between it and the colour.
        let gap = rune::Shadow {
            spread: 2.0,
            ..ring(look.up)
        };
        let around = rune::Shadow {
            spread: 4.0,
            ..ring(look.ink)
        };
        all.child(one.box_shadow(around).box_shadow(gap))
    })
}

fn spacings(style: Style, look: &Look) -> El {
    let (back, up) = if look.dark {
        (look.fill2, blend(look.bg, look.ink, 0.16))
    } else {
        (look.fill, look.up)
    };
    let all = row()
        .padding(2.0)
        .radius(look.corner(8.0))
        .fill(back)
        .role("radiogroup")
        .label("Spacing")
        .focus_group();
    Spacing::ALL.into_iter().fold(all, |all, spacing| {
        let chosen = style.spacing == spacing;
        let ink = if chosen { look.ink } else { look.mut_ };
        let one = row()
            .key(format!("spacing-{}", spacing.name()))
            .role("radio")
            .label(spacing.name())
            .checked(chosen)
            .focusable(true)
            .h(24.0)
            .px(12.0)
            .center_y()
            .radius(look.corner(6.0))
            .child(text(spacing.name()).font(MEDIUM).color(ink))
            .on_press(move |window: &mut Window, tx: &mut Tx| {
                window.restyle(
                    Style {
                        spacing,
                        ..window.style
                    },
                    tx,
                )
            });
        all.child(if chosen {
            one.fill(up).box_shadow(below(1.0, 2.0, Color::BLACK.alpha(0.16)))
        } else {
            one
        })
    })
}

/// A slider, and its number after it.
fn slider(style: Style, of: Scale, look: &Look) -> El {
    let (low, high) = of.ends();
    let number = style.scale(of);
    let part = f32::from(number - low) / f32::from(high - low);
    let middle = HANDLE / 2.0 + part * (SLIDER - HANDLE);
    // What a browser draws for the design: a light or a dark track, and a line around both parts of it.
    let grey = Color::srgb(0x767676).alpha(0.5);
    let (track, empty, full) = if look.dark {
        let line = Color::srgb(0x858585);
        (Color::srgb(0x3b3b3b), line, line)
    } else {
        (
            Color::srgb(0xefefef),
            Color::srgb(0xb2b2b2),
            blend(look.acc, grey.alpha(1.0), 0.5),
        )
    };
    let bar = |line: Color, fill: Color| el().h(8.0).radius(4.0).fill(fill).border(1.0, line);
    let filled = el()
        .absolute(0.0, 4.0)
        .w(middle)
        .h(8.0)
        .clip_x()
        .child(bar(full, look.acc).w(SLIDER));
    let all = el()
        .key(format!("slide-{}", of.name()))
        .role("slider")
        .label(of.name())
        .range_value(number.into(), low.into(), high.into())
        .focusable(true)
        .size(SLIDER, HANDLE)
        .child(bar(empty, track).absolute(0.0, 4.0).w(SLIDER))
        .child(filled)
        .child(
            el().absolute(middle - HANDLE / 2.0, 0.0)
                .size(HANDLE, HANDLE)
                .radius(HANDLE / 2.0)
                .fill(look.acc),
        )
        .on_drag(move |window: &mut Window, drag: &mut Drag, tx: &mut Tx| {
            window.slide(of, drag, tx);
        })
        .on_step(move |window: &mut Window, by: i32, tx: &mut Tx| {
            let mut style = window.style;
            style.set_scale(of, i32::from(style.scale(of)) + by);
            window.restyle(style, tx);
        })
        .on_step_limit(move |window: &mut Window, last: bool, tx: &mut Tx| {
            let mut style = window.style;
            style.set_scale(of, i32::from(if last { high } else { low }));
            window.restyle(style, tx);
        });
    let said = text(format!("{number}%")).font(NUMBER).color(look.mut_);
    row()
        .gap(16.0)
        .center_y()
        .child(all)
        .child(row().w(48.0).justify_end().child(said))
}

impl Window {
    /// Opens the sheet.
    pub(crate) fn open_appearance(&mut self) {
        self.menu = None;
        self.over = Some(Over::Appearance);
    }

    /// Draws everything in another style from now on, and keeps it.
    pub(crate) fn restyle(&mut self, style: Style, tx: &mut Tx) {
        if style.behind != self.style.behind {
            self.background.see_through(self.texture(style.behind));
        }
        self.style = style;
        let Some(file) = &self.kept else { return };
        if let Err(error) = style.write(file) {
            self.say(format!("The look could not be kept: {error}"), true, tx);
        }
    }

    /// Puts something else behind the conversation, with a ring of light. Random picks again each time.
    pub(crate) fn put_behind(&mut self, behind: Behind, tx: &mut Tx) {
        if behind == Behind::Random {
            self.drawn = any_texture();
        }
        self.background.see_through(self.texture(behind));
        self.restyle(Style { behind, ..self.style }, tx);
        self.ring_out(tx);
    }

    /// The texture that is seen.
    pub(crate) fn texture(&self, behind: Behind) -> Option<Texture> {
        match behind {
            Behind::Random => Some(self.drawn),
            Behind::Nothing => None,
            Behind::Light(texture) => Some(texture),
        }
    }

    /// Follows the hand from where it pressed, since the slider itself moves while everything is made larger.
    fn slide(&mut self, of: Scale, drag: &mut Drag, tx: &mut Tx) {
        let long = SLIDER - HANDLE;
        if drag.phase == Phase::Down {
            drag.data = ((drag.x - HANDLE / 2.0) / long).clamp(0.0, 1.0);
        }
        let (low, high) = of.ends();
        let part = (drag.data + drag.dx / long).clamp(0.0, 1.0);
        let to = f32::from(low) + part * f32::from(high - low);
        let mut style = self.style;
        style.set_scale(of, to.round() as i32);
        match drag.phase {
            Phase::Down | Phase::Move => self.style = style,
            Phase::Up => self.restyle(style, tx),
        }
    }
}

#[cfg(test)]
mod tests;
