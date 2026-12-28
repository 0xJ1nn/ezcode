//! The window: what it knows, and how the two sides lie on the desk.

use std::cell::Cell;

use rune::{App, AppSpec, Cx, El, FontSmoothing, TextEdit, Titlebar, Tx, row};

use crate::background::{Background, Texture};
use crate::conversation::RISE;
use crate::look::{FAMILIES, FONTS, Theme};
use crate::session::{Choices, Part, Row, Standing};
use crate::{sheet, sidebar};

/// How long a dot stays before the light goes on, in seconds.
const TICK: f64 = 0.1;
/// How long a picture of the shine and the bars stays, in seconds: as long as one of the background.
const PICTURE: f64 = 0.030;

/// Everything one window shows.
#[derive(Debug)]
pub struct Window {
    /// Its colours.
    pub theme: Theme,
    /// Whether the left side shows.
    pub side: bool,
    /// Your name.
    pub name: String,
    /// Every session.
    pub sessions: Vec<Row>,
    /// The session that shows.
    pub shown: Option<String>,
    /// Its conversation.
    pub talk: Vec<Part>,
    /// How long it has worked on what it does.
    pub working_for: String,
    /// What the next message is sent with.
    pub choices: Choices,
    /// What is typed and not sent.
    pub typed: TextEdit,
    /// What the prompt box says while it is empty.
    pub hint: String,
    /// The light behind the conversation.
    pub background: Background,
    /// The dots, counted in steps.
    pub(crate) tick: usize,
    now: f64,
    /// The message that was sent last and when, until it has risen.
    fresh: Option<(usize, f64)>,
    /// Whether the system asks for less motion, which only the drawing side is told.
    still: Cell<bool>,
}

impl Window {
    /// An empty window in `theme`, with its light seen through `texture`.
    #[must_use]
    pub fn new(theme: Theme, texture: Option<Texture>, choices: Choices) -> Self {
        Self {
            theme,
            side: true,
            name: String::new(),
            sessions: Vec::new(),
            shown: None,
            talk: Vec::new(),
            working_for: String::new(),
            choices,
            typed: TextEdit::default(),
            hint: String::new(),
            background: Background::new(texture),
            tick: 0,
            now: 0.0,
            fresh: None,
            still: Cell::new(false),
        }
    }

    /// The session that shows.
    #[must_use]
    pub fn session(&self) -> Option<&Row> {
        let id = self.shown.as_deref()?;
        self.sessions.iter().find(|row| row.id == id)
    }

    pub(crate) fn show(&mut self, id: &str) {
        self.shown = Some(id.to_owned());
    }

    pub(crate) fn open_or_close(&mut self, at: usize) {
        if let Some(Part::Steps { open, .. }) = self.talk.get_mut(at) {
            *open = !*open;
        }
    }

    pub(crate) fn send(&mut self, tx: &mut Tx) {
        let words = self.typed.text.trim().to_owned();
        if words.is_empty() {
            return;
        }
        let note = if self.works() {
            "Will be read after this step"
        } else {
            "Sent"
        };
        self.fresh = Some((self.talk.len(), tx.clock()));
        self.talk.push(Part::You {
            words,
            note: Some(note),
        });
        self.typed = TextEdit::default();
        tx.scroll_to_bottom("flow");
        tx.read_layout("sheet", |_: &mut Self, sheet, tx| {
            tx.read_layout("prompt-box", move |window: &mut Self, prompt, _| {
                window.ring(sheet, prompt)
            });
        });
    }

    /// Sends a ring of light out from the middle of the prompt box.
    fn ring(&mut self, sheet: Option<[f32; 4]>, prompt: Option<[f32; 4]>) {
        let (Some([left, top, ..]), Some([x, y, wide, high])) = (sheet, prompt) else {
            return;
        };
        if !self.still.get() {
            self.background.ring([x + wide / 2.0 - left, y + high / 2.0 - top]);
        }
    }

    /// Whether the part at this place was sent just now.
    pub(crate) fn is_fresh(&self, at: usize) -> bool {
        self.fresh.is_some_and(|(fresh, _)| fresh == at)
    }

    fn works(&self) -> bool {
        self.session().is_some_and(|row| row.standing == Standing::Working)
    }

    /// The time of what moves smoothly, or none while the system asks for less motion.
    pub(crate) fn moment(&self) -> Option<f64> {
        (!self.still.get()).then_some(self.now)
    }

    /// Moves what moves by itself. True when the window has to be drawn again.
    pub fn step(&mut self, now: f64, tx: &mut Tx) -> bool {
        if self.still.get() || !tx.window_visible() {
            return false;
        }
        if self.fresh.is_some_and(|(_, since)| now - since > f64::from(RISE)) {
            self.fresh = None;
        }
        let works = self.works();
        self.background.step(now, if works { 1.0 } else { 0.0 }, tx);
        let every = if works || self.choices.at_the_top() {
            PICTURE
        } else if self.sessions.iter().any(|row| row.standing == Standing::Working) {
            TICK
        } else {
            return false;
        };
        let due = now - self.now >= every;
        if due {
            self.now = now;
            self.tick = (now / TICK) as usize;
        }
        tx.wake_at(self.now + every);
        due
    }
}

/// A named change to the first state, for a picture without a window.
pub type Scene = (&'static str, fn(&mut Window));

/// The app with its first state. It draws its own title bar, so the sheets reach the top of the window.
pub fn app(first: fn() -> Window, scenes: &'static [Scene]) -> App<Window> {
    let mut spec = AppSpec::new("ezCODE", (1440.0, 900.0), first, view);
    spec.scenes = scenes;
    spec.fonts = FONTS;
    spec.families = FAMILIES;
    spec.poll = Some(Window::step);
    let app = App::new(spec).titlebar(Titlebar::new(64.0).traffic_lights(24.0, 26.0));
    // The type of the design is drawn without the weight macOS adds to it.
    if cfg!(target_os = "macos") {
        app.font_smoothing(FontSmoothing::Off)
    } else {
        app
    }
}

/// Draws the window.
fn view(window: &Window, cx: &mut Cx<Window>) -> El {
    window.still.set(cx.is_reduced_motion());
    let look = window.theme.look();
    let desk = row().w_full().h_full().padding(8.0).gap(8.0).fill(look.side);
    let desk = if window.side {
        desk.child(sidebar::side(window, &look))
    } else {
        desk
    };
    desk.child(sheet::sheet(window, cx, &look))
}
