//! Decides when a frame is worth drawing, and how long nothing needs to happen.

use ez_motion::scenes::{FRAMES, LOOP_MS};

use crate::store::AppState;

/// The least time between two frames, however fast keys and the wheel come in.
const INPUT_MS: u64 = 8;
/// The time between frames while text comes in.
const NEWS_MS: u64 = 33;
/// The time between frames while only a spinner or a light moves.
const MOTION_MS: u64 = 33;
/// The time between frames of the turning object.
const OBJECT_MS: u64 = 33;
/// The time between frames of the scene on Home.
const SCENE_MS: u64 = LOOP_MS / FRAMES;
/// How often the ages of sessions are drawn again.
const AGES_MS: u64 = 30_000;

/// When the next frame is due.
#[derive(Debug, Default)]
pub(super) struct Pace {
    wanted: Option<u64>,
    last_ms: Option<u64>,
    moving: Option<u64>,
}

impl Pace {
    /// The user did something: draw as soon as possible.
    pub(super) fn input(&mut self) {
        self.want(INPUT_MS);
    }

    /// The worker sent something: draw with the next few of its kind.
    pub(super) fn news(&mut self) {
        self.want(NEWS_MS);
    }

    fn want(&mut self, gap: u64) {
        self.wanted = Some(self.wanted.map_or(gap, |have| have.min(gap)));
    }

    /// Whether something was taken in that no frame shows yet.
    pub(super) fn behind(&self) -> bool {
        self.wanted.is_some()
    }

    /// How long until the next frame is due. Zero means now.
    pub(super) fn wait_ms(&self, state: &AppState) -> u64 {
        let Some(last) = self.last_ms else { return 0 };
        // One more frame after the last move, so nothing is left half way.
        let moving = gap(state).or(self.moving);
        let gap = [self.wanted, moving].into_iter().flatten().min().unwrap_or(AGES_MS);
        (last + gap).saturating_sub(state.tick_ms)
    }

    /// A frame was drawn.
    pub(super) fn drawn(&mut self, state: &AppState) {
        self.wanted = None;
        self.moving = gap(state);
        self.last_ms = Some(state.tick_ms);
    }
}

fn gap(state: &AppState) -> Option<u64> {
    let steady = if state.is_working() {
        Some(MOTION_MS)
    } else if state.shows_object() {
        Some(OBJECT_MS)
    } else if state.shows_scene() {
        Some(SCENE_MS)
    } else {
        None
    };
    [steady, state.glides.gap_ms()].into_iter().flatten().min()
}

#[cfg(test)]
mod tests {
    use ez_core::Motion;
    use ez_protocol::{MemberState, ModelId};

    use super::Pace;
    use crate::store::{AppState, Screen, TranscriptItem};

    fn session() -> AppState {
        let model = ModelId {
            provider: "fake".to_owned(),
            id: "scripted".to_owned(),
        };
        let mut state = AppState::new(Screen::Session, "~/checkout", model);
        state.view.transcript.push(TranscriptItem::note("ready"));
        state.tick_ms = 1_000;
        state
    }

    #[test]
    fn a_waiting_session_sleeps_and_wakes_at_once() {
        let state = session();
        let mut pace = Pace::default();
        assert_eq!(pace.wait_ms(&state), 0);
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 30_000);
        pace.news();
        assert_eq!(pace.wait_ms(&state), 33);
        pace.input();
        assert_eq!((pace.wait_ms(&state), pace.behind()), (8, true));
    }

    #[test]
    fn a_working_session_moves_and_gets_one_frame_more_when_it_stops() {
        let mut state = session();
        let mut pace = Pace::default();
        state.view.member_state = MemberState::Thinking;
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 33);
        state.view.member_state = MemberState::Idle;
        assert_eq!(pace.wait_ms(&state), 33);
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 30_000);
    }

    #[test]
    fn the_scene_and_the_cube_move_only_with_full_motion() {
        let mut state = session();
        let mut pace = Pace::default();
        state.screen = Screen::Home;
        state.motion = Motion::Full;
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 100);
        state.screen = Screen::Onboarding;
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 33);
        state.motion = Motion::Off;
        pace.drawn(&state);
        assert_eq!(pace.wait_ms(&state), 30_000);
    }
}
