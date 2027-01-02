//! The window: what it knows, and what you do in it.

use std::cell::Cell;
use std::path::PathBuf;

use rune::{FileDialogOptions, FileDialogResult, KeyEvent, TextEdit, Tx};

use ez_protocol::ApprovalReply;

use crate::{
    background::{Background, Texture},
    board::Board,
    connect::Connect,
    conversation::RISE,
    crew_sprites::SpriteClock,
    crew_view::Section,
    effort::Glow,
    find::Find,
    live::Live,
    menu::Menu,
    offers::Offer,
    over::Over,
    panel::View,
    session::{Choices, Part, Row, Seconds, Standing},
    style::Style,
    tale::{QUEUED, SENT, Tale},
};

/// How long a dot stays before the light goes on, in seconds.
const TICK: f64 = 0.1;
/// How long a picture of the shine and the bars stays, in seconds: as long as one of the background.
const PICTURE: f64 = 0.030;
/// How long a short message stays, in seconds.
const TOAST: f64 = 2.2;

/// Everything one window shows.
#[derive(Debug)]
pub struct Window {
    /// How it looks.
    pub style: Style,
    /// Whether the left side shows.
    pub side: bool,
    /// Active top-level rail section.
    pub section: Section,
    /// Whether the panel shows, once you have said so. Until then it does where there is room.
    pub panel: Option<bool>,
    /// Which view of the panel shows.
    pub view: View,
    /// The path of the file that is open in it.
    pub file: Option<String>,
    /// The cards in the panel.
    pub board: Board,
    /// What you wrote on the card for it.
    pub note: TextEdit,
    /// How many tokens the model of the session can hold, when that is known.
    pub room: Option<u64>,
    /// Your name.
    pub name: String,
    /// Every session.
    pub sessions: Vec<Row>,
    /// The session that shows. Without one, the start of a new session does.
    pub shown: Option<String>,
    /// Its conversation.
    pub tale: Tale,
    /// What the next message is sent with.
    pub choices: Choices,
    /// What is typed and not sent.
    pub typed: TextEdit,
    /// The light behind the conversation.
    pub background: Background,
    /// The time by which everything says how long it took.
    pub seconds: Seconds,
    /// Whether to draw the parts of the design that nothing stands behind yet.
    pub whole: bool,
    /// Where a new session works.
    pub project: Option<PathBuf>,
    /// The folders that sessions work in, the last used first.
    pub projects: Vec<PathBuf>,
    /// The models to choose from.
    pub offers: Vec<Offer>,
    /// The menu that is open.
    pub menu: Option<Menu>,
    /// The sheet that is open over the window.
    pub over: Option<Over>,
    /// What the search looks for.
    pub(crate) find: Find,
    /// The provider you connect.
    pub connect: Connect,
    /// Live MCP servers, skills, and hooks reported by `ez-server`.
    pub(crate) ext: crate::extensions::ExtensionsState,
    /// Live crew members, look packs, and custom widgets reported by `ez-server`.
    pub(crate) views: crate::crew_view::DesktopViews,
    /// Live animation clock for exported 3D crew sprite sheets.
    pub(crate) sprites: SpriteClock,
    /// The file its look is kept in, unless it only shows a sample.
    pub(crate) kept: Option<PathBuf>,
    /// The texture that was drawn for a background that is to be random.
    pub(crate) drawn: Texture,
    /// The project whose sessions the list shows, when that is only one.
    pub(crate) only: Option<String>,
    /// A short message, whether it is bad news, and until when it stays.
    pub(crate) toast: Option<(String, bool, f64)>,
    /// The picture of the effort.
    pub(crate) glow: Glow,
    /// What is behind the window, unless it only shows a sample.
    pub(crate) live: Option<Live>,
    /// The dots, counted in steps.
    pub(crate) tick: usize,
    now: f64,
    /// The message that was sent last and when, until it has risen.
    fresh: Option<(u64, f64)>,
    /// Whether the system asks for less motion, which only the drawing side is told.
    pub(crate) still: Cell<bool>,
    /// Whether there is room for the panel beside the conversation, which only the drawing side knows.
    pub(crate) roomy: Cell<bool>,
}

impl Window {
    /// An empty window in `style`. A random background is seen through `drawn`.
    #[must_use]
    pub fn new(style: Style, drawn: Texture, choices: Choices) -> Self {
        let mut window = Self {
            style,
            side: true,
            section: Section::Sessions,
            panel: None,
            view: View::Widgets,
            file: None,
            board: Board::default(),
            note: TextEdit::default(),
            room: None,
            name: String::new(),
            sessions: Vec::new(),
            shown: None,
            tale: Tale::default(),
            choices,
            typed: TextEdit::default(),
            background: Background::new(None),
            seconds: 0,
            whole: false,
            project: None,
            projects: Vec::new(),
            offers: Vec::new(),
            menu: None,
            over: None,
            find: Find::default(),
            connect: Connect::default(),
            ext: crate::extensions::ExtensionsState::default(),
            views: crate::crew_view::DesktopViews::default(),
            sprites: SpriteClock::default(),
            kept: None,
            drawn,
            only: None,
            toast: None,
            glow: Glow::default(),
            live: None,
            tick: 0,
            now: 0.0,
            fresh: None,
            still: Cell::new(false),
            roomy: Cell::new(true),
        };
        window.background.see_through(window.texture(style.behind));
        window
    }

    /// The session that shows.
    #[must_use]
    pub fn session(&self) -> Option<&Row> {
        let id = self.shown.as_deref()?;
        self.sessions.iter().find(|row| row.id == id)
    }

    /// Opens a session's folder or switches the active session.
    pub(crate) fn show(&mut self, id: &str, tx: &mut Tx) {
        if self.shown.as_deref() == Some(id) {
            return;
        }
        if self.live.is_some() {
            self.turn_to(Some(id));
        } else {
            self.shown = Some(id.to_owned());
        }
        self.fresh = None;
        tx.focus("message", false);
    }

    /// The name of the conversation on screen. Each session has a frame of its own, which opens at its end.
    pub(crate) fn flow(&self) -> String {
        format!("flow-{}", self.shown.as_deref().unwrap_or_default())
    }

    /// Begins a new session: it starts with its first message.
    pub fn new_session(&mut self, tx: &mut Tx) {
        if self.shown.is_some() {
            if self.live.is_some() {
                self.turn_to(None);
            } else {
                self.shown = None;
            }
            self.fresh = None;
            self.panel = self.panel.filter(|shows| !shows);
        }
        tx.focus("message", false);
    }

    pub(crate) fn open_or_close(&mut self, at: usize) {
        if let Some(Part::Steps { open, .. }) = self.tale.talk.get_mut(at) {
            *open = !*open;
        }
    }
    pub(crate) fn open_menu(&mut self, menu: Menu) {
        if menu == Menu::Model {
            self.look_up_models();
        }
        self.menu = Some(menu);
    }
    pub(crate) fn answer(&mut self, number: u64, reply: ApprovalReply) {
        self.tale.ask = None;
        self.reply(number, reply);
    }

    pub(crate) fn send(&mut self, tx: &mut Tx) {
        let words = self.typed.text.trim().to_owned();
        if words.is_empty() {
            return;
        }
        if let Some(ask) = &self.tale.ask {
            // Words are an answer too: they say what to do instead.
            let number = ask.number;
            self.reply(number, ApprovalReply::Reply(words.clone()));
            let at = self.tale.instead(words);
            self.typed = TextEdit::default();
            return self.show_sent(at, tx);
        }
        if self.live.is_some() {
            if self.choices.model.is_empty() {
                return self.open_menu(Menu::Model);
            }
            if self.shown.is_none() && self.project.is_none() {
                return self.open_folder(tx);
            }
        }
        self.typed = TextEdit::default();
        self.speak(words, tx);
    }

    /// Says something to the session.
    pub(crate) fn speak(&mut self, words: String, tx: &mut Tx) {
        let at = if self.live.is_some() {
            self.pass_on(&words)
        } else {
            let note = if self.works() { QUEUED } else { SENT };
            self.tale.send(words, note)
        };
        self.show_sent(at, tx);
    }

    /// Goes to the message at `at`, which was just sent.
    fn show_sent(&mut self, at: usize, tx: &mut Tx) {
        self.fresh = self.tale.talk.name(at).map(|name| (name, tx.clock()));
        tx.scroll_to_bottom(self.flow());
        // The first message moves the prompt box from the middle to the bottom, and the keyboard goes with it.
        tx.focus("message", false);
        self.ring_out(tx);
    }

    /// Asks for a folder and begins a new session in it.
    pub fn open_folder(&mut self, tx: &mut Tx) {
        self.menu = None;
        let options = FileDialogOptions {
            title: "Open a folder".to_owned(),
            directory: self.project.clone(),
            ..FileDialogOptions::default()
        };
        tx.open_folder(options, |window: &mut Self, folder: FileDialogResult, tx| {
            let Ok(Some(folder)) = folder else { return };
            window.projects.retain(|known| *known != folder);
            window.projects.insert(0, folder.clone());
            window.project = Some(folder);
            window.new_session(tx);
        });
    }

    /// Asks for files and names them in the message, as the session reads them.
    pub(crate) fn attach(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Attach files".to_owned(),
            directory: self.project.clone(),
            ..FileDialogOptions::default()
        };
        tx.open_files(options, |window: &mut Self, files, tx| {
            for file in files.ok().flatten().unwrap_or_default() {
                window.typed.insert(&format!("@{} ", file.display()));
            }
            tx.focus("message", false);
        });
    }

    /// Keys that work wherever you are.
    pub(crate) fn key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if key.is_command('n') {
            self.section = Section::Sessions;
            self.new_session(tx);
        } else if key.is_command('o') {
            self.open_folder(tx);
        } else if key.is_command('b') {
            self.side = !self.side;
        } else if key.is_command('.') {
            self.turn_panel();
        } else if key.is_command('k') {
            self.open_find();
        } else {
            return self.section_key(key) || self.stop_on(key);
        }
        true
    }

    /// Stops the work when the key is Escape, or puts the open plan away. True when there was something to leave.
    pub(crate) fn stop_on(&mut self, key: &KeyEvent) -> bool {
        if key.key != rune::Key::Escape || self.menu.is_some() {
            return false;
        }
        if !self.works() {
            return self.leave_plan();
        }
        self.stop();
        true
    }

    pub(crate) fn is_fresh(&self, at: usize) -> bool {
        self.fresh
            .is_some_and(|(fresh, _)| self.tale.talk.name(at) == Some(fresh))
    }
    pub(crate) fn works(&self) -> bool {
        self.session().is_some_and(|row| row.standing == Standing::Working)
    }
    pub(crate) fn moment(&self) -> Option<f64> {
        (!self.still.get()).then_some(self.now)
    }

    pub(crate) fn say(&mut self, words: String, bad: bool, tx: &mut Tx) {
        let until = tx.clock() + TOAST;
        self.toast = Some((words, bad, until));
        tx.wake_at(until);
    }

    /// Takes in what happened, and moves what moves by itself. True when the window has to be drawn again.
    pub fn step(&mut self, now: f64, tx: &mut Tx) -> bool {
        let (heard, counted) = (self.hear(tx), self.count_time(tx));
        let gone = self.toast.take_if(|(_, _, until)| now >= *until).is_some();
        if let Some((_, _, until)) = &self.toast {
            tx.wake_at(*until);
        }
        self.move_on(now, tx) || heard || counted || gone
    }

    fn move_on(&mut self, now: f64, tx: &mut Tx) -> bool {
        let lift = self.lift();
        if self.still.get() {
            self.glow.rest(lift);
            self.sprites.tick(now, true);
            return false;
        }
        if !tx.window_visible() {
            return false;
        }
        if self.shows_crew_sprites() {
            self.sprites.tick(now, false);
            tx.wake_at(self.sprites.next_wake());
        }
        if self.fresh.is_some_and(|(_, since)| now - since > f64::from(RISE)) {
            self.fresh = None;
        }
        let works = self.works();
        let busy = works || self.shown.is_none() || self.over == Some(Over::Providers);
        if self.background.is_lit() || self.over == Some(Over::Appearance) {
            let wanted = if busy { 0.2 + 0.8 * lift } else { 0.0 };
            self.background.step(now, wanted, tx);
        }
        if self.menu == Some(Menu::Effort) {
            self.glow.step(now, lift, tx);
        }
        let every = if works || self.choices.at_the_top() || self.waits_for_a_provider() {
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
