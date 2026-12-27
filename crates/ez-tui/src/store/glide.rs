//! Values on their way to where they belong, so that what they place moves there instead of jumping.
//!
//! Each frame covers a share of the way that is left, by the time that passed. A new target in the middle of the way
//! needs nothing special, and a slow terminal gets fewer steps in the same time.

use ez_core::Motion;

use crate::store::Screen;

/// The time between two frames while something glides.
const FRAME_MS: u64 = 16;
/// The time between two frames while only a reply is written out.
const LETTERS_MS: u64 = 33;

/// What glides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Glide {
    /// The first line of the conversation in sight.
    Conversation,
    /// How much of the reply that comes in is written out.
    Reply,
    /// The first line in sight of a list in a dialog.
    List,
    /// The light on the open tab: its left end.
    TabLeft,
    /// The light on the open tab: its length.
    TabWidth,
    /// The prompt box: its left end.
    PromptLeft,
    /// The prompt box: its last row.
    PromptBottom,
    /// The prompt box: its width.
    PromptWidth,
    /// How much of a dialog that opens is there, 0 to 1.
    Dialog,
    /// How much of a toast that comes is there, 0 to 1.
    Toast,
}

impl Glide {
    /// The time in which about two thirds of the way are covered.
    const fn lasts_ms(self) -> f32 {
        match self {
            Self::Conversation | Self::List => 45.0,
            Self::Dialog | Self::Toast => 40.0,
            Self::TabLeft | Self::TabWidth => 50.0,
            Self::PromptLeft | Self::PromptBottom | Self::PromptWidth => 60.0,
            Self::Reply => 80.0,
        }
    }

    /// How near is there: less than anyone can see.
    const fn near(self) -> f32 {
        match self {
            Self::Dialog | Self::Toast => 0.02,
            Self::Conversation
            | Self::Reply
            | Self::List
            | Self::TabLeft
            | Self::TabWidth
            | Self::PromptLeft
            | Self::PromptBottom
            | Self::PromptWidth => 0.5,
        }
    }
}

/// Where a value is, and where it goes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Way {
    /// Where it starts when it was not on screen before.
    pub from: f32,
    /// Where it goes.
    pub to: f32,
    /// The longest way it takes; from further off it jumps the rest.
    pub most: f32,
}

impl Way {
    /// To a line of something that shows `view` lines, from no further than one view away.
    pub(crate) const fn line(to: usize, view: usize) -> Self {
        let to = to as f32;
        let most = view as f32;
        Self { from: to, to, most }
    }

    /// To a cell, however far it is.
    pub(crate) const fn cell(to: u16) -> Self {
        let to = to as f32;
        Self {
            from: to,
            to,
            most: f32::MAX,
        }
    }

    /// From nothing to all of it.
    pub(crate) const IN: Self = Self {
        from: 0.0,
        to: 1.0,
        most: 1.0,
    };
}

#[derive(Debug, Clone, Copy)]
struct Value {
    what: Glide,
    at: f32,
    moves: bool,
    drawn_ms: u64,
    is_shown: bool,
}

/// What a frame shows. In another place, what glided in the last one has nothing to do with this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub screen: Screen,
    pub session: String,
    pub size: (u16, u16),
}

/// Everything that glides now.
#[derive(Debug, Default)]
pub(crate) struct Glides {
    /// Whether frames follow each other in time. A single picture shows everything where it belongs.
    pub is_live: bool,
    glides: bool,
    now_ms: u64,
    place: Option<Place>,
    values: Vec<Value>,
}

impl Glides {
    /// Starts a frame.
    pub(crate) fn begin(&mut self, now_ms: u64, motion: Motion, place: Place) {
        self.now_ms = now_ms;
        self.glides = self.is_live && motion != Motion::Off;
        let kept = |what: Glide, last: &Place| match what {
            Glide::Conversation | Glide::Reply => last.session == place.session,
            Glide::List => last.screen == place.screen,
            Glide::TabLeft
            | Glide::TabWidth
            | Glide::PromptLeft
            | Glide::PromptBottom
            | Glide::PromptWidth
            | Glide::Dialog
            | Glide::Toast => true,
        };
        if let Some(last) = &self.place
            && *last != place
        {
            let same_size = last.size == place.size;
            self.values.retain(|value| same_size && kept(value.what, last));
        }
        self.place = Some(place);
        for value in &mut self.values {
            value.is_shown = false;
        }
    }

    /// Ends a frame. What it did not show is no longer on its way.
    pub(crate) fn end(&mut self) {
        self.values.retain(|value| value.is_shown);
    }

    /// Where `what` is in this frame.
    pub(crate) fn to(&mut self, what: Glide, way: Way) -> f32 {
        if !self.glides {
            return way.to;
        }
        let value = self.value(what, way.from);
        // After a rest the first step is one frame long, however long the rest was.
        let passed = if value.moves {
            self.now_ms.saturating_sub(value.drawn_ms)
        } else {
            FRAME_MS
        };
        let left = (value.at - way.to).clamp(-way.most, way.most) * (-(passed as f32) / what.lasts_ms()).exp();
        let moves = left.abs() > what.near();
        let at = if moves { way.to + left } else { way.to };
        self.keep(what, at, moves);
        at
    }

    /// Puts `what` in its place at once, for others to start from.
    pub(crate) fn put(&mut self, what: Glide, at: f32) {
        if self.glides {
            self.keep(what, at, false);
        }
    }

    /// How long until the next frame, while something is on its way.
    pub(crate) fn gap_ms(&self) -> Option<u64> {
        let moving = self.values.iter().filter(|value| value.moves);
        moving
            .map(|value| {
                if value.what == Glide::Reply {
                    LETTERS_MS
                } else {
                    FRAME_MS
                }
            })
            .min()
    }

    fn value(&self, what: Glide, from: f32) -> Value {
        let found = self.values.iter().find(|value| value.what == what);
        found.copied().unwrap_or(Value {
            what,
            at: from,
            moves: false,
            drawn_ms: self.now_ms,
            is_shown: true,
        })
    }

    fn keep(&mut self, what: Glide, at: f32, moves: bool) {
        self.values.retain(|value| value.what != what);
        self.values.push(Value {
            what,
            at,
            moves,
            drawn_ms: self.now_ms,
            is_shown: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use ez_core::Motion;
    use ez_protocol::ModelId;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    use super::{Glide, Glides, Place, Way};
    use crate::screens::render;
    use crate::store::{AppState, Screen, TranscriptItem};

    fn place(session: &str) -> Place {
        Place {
            screen: Screen::Session,
            session: session.to_owned(),
            size: (80, 24),
        }
    }

    fn live() -> Glides {
        Glides {
            is_live: true,
            ..Glides::default()
        }
    }

    fn step(glides: &mut Glides, now_ms: u64, session: &str, line: usize) -> f32 {
        glides.begin(now_ms, Motion::Full, place(session));
        let at = glides.to(Glide::Conversation, Way::line(line, 20));
        glides.end();
        at
    }

    #[test]
    fn a_line_glides_and_then_rests() {
        let mut glides = live();
        assert_eq!(step(&mut glides, 0, "a", 0), 0.0);
        assert_eq!(glides.gap_ms(), None);
        let first = step(&mut glides, 60_000, "a", 10);
        assert!(
            first > 1.0 && first < 5.0,
            "one step after a long rest, not all of it: {first}"
        );
        assert_eq!(glides.gap_ms(), Some(16));
        let next = step(&mut glides, 60_016, "a", 10);
        assert!(next > first && next < 10.0, "{next}");
        assert_eq!(step(&mut glides, 60_300, "a", 10), 10.0);
        assert_eq!(glides.gap_ms(), None);
    }

    #[test]
    fn a_long_way_is_one_view_and_another_session_or_no_motion_is_none() {
        let mut glides = live();
        step(&mut glides, 0, "a", 0);
        assert!(step(&mut glides, 16, "a", 9_000) > 8_980.0);
        assert_eq!(step(&mut glides, 32, "b", 50), 50.0);
        glides.begin(48, Motion::Off, place("b"));
        assert_eq!(glides.to(Glide::Conversation, Way::line(5, 20)), 5.0);
    }

    #[test]
    fn what_left_the_screen_asks_for_no_more_frames() {
        let mut glides = live();
        glides.begin(0, Motion::Full, place("a"));
        assert!(glides.to(Glide::Dialog, Way::IN) < 1.0);
        glides.end();
        assert_eq!(glides.gap_ms(), Some(16));
        glides.begin(16, Motion::Full, place("a"));
        glides.end();
        assert_eq!(glides.gap_ms(), None);
    }

    fn session() -> AppState {
        let model = ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        };
        let mut state = AppState::new(Screen::Session, "~/checkout", model);
        state.glides.is_live = true;
        state
    }

    fn frame(state: &mut AppState, now_ms: u64) -> String {
        state.tick_ms = now_ms;
        let area = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(area);
        render(&mut buf, area, state);
        let rows = buf.content.chunks(80);
        rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
            .collect()
    }

    fn reply(text: &str) -> TranscriptItem {
        TranscriptItem::Reply {
            at: "10:00".to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_reply_is_written_out_and_whole_when_its_turn_ends() {
        let mut state = session();
        state.view.turn_active = true;
        state
            .view
            .transcript
            .push(reply("The first words of it, and the last."));
        let first = frame(&mut state, 0);
        assert!(first.contains("The") && !first.contains("last."), "{first}");
        assert_eq!(state.glides.gap_ms(), Some(33));
        let then = frame(&mut state, 800);
        assert!(then.contains("and the last."), "{then}");
        assert_eq!(state.glides.gap_ms(), None);

        let mut state = session();
        state.view.turn_active = true;
        state.view.transcript.push(reply("Größe: 日本語, all of it at once."));
        frame(&mut state, 0);
        state.view.turn_active = false;
        assert!(frame(&mut state, 16).contains("all of it at once."));
    }

    #[test]
    fn the_prompt_moves_down_when_the_first_message_is_sent() {
        let row = |screen: &str| screen.lines().position(|line| line.contains("ez ›"));
        let mut state = session();
        let home = row(&frame(&mut state, 0));
        state.view.transcript.push(reply("hello"));
        let first = row(&frame(&mut state, 1_000));
        let last = row(&frame(&mut state, 2_000));
        assert!(
            home < last && first < last && home <= first,
            "{home:?} {first:?} {last:?}"
        );
        assert_eq!(state.glides.gap_ms(), None);
    }

    #[test]
    fn a_dialog_can_be_used_from_its_first_frame() {
        let mut state = session();
        state.view.transcript.push(reply("hello"));
        frame(&mut state, 0);
        state.screen = Screen::Help;
        frame(&mut state, 1_000);
        assert!(state.hits.iter().any(|hit| hit.target == "key:back"));
        assert!(state.dialog.is_some_and(|(_, there)| there < 1.0));
        frame(&mut state, 1_400);
        assert!(state.dialog.is_some_and(|(_, there)| there >= 1.0));
    }
}
